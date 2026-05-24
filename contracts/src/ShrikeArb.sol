// SPDX-License-Identifier: MIT
pragma solidity ^0.8.24;

// ─────────────────────────────────────────────────────────────────────────────
// SHRIKE — Flash-Arb Execution Contract  v2.3
// Security model (unchanged):
//   • owner-only execute functions
//   • approved flash pool whitelist
//   • _pendingFlashPool guard
//   • nonReentrant on executeArb / executeArb3Hop only
//   • deadline guard on every call
//   • minProfit slippage guard
//   • pause switch
//   • no receive()
// ─────────────────────────────────────────────────────────────────────────────

uint8 constant POOL_TYPE_KODIAK_V2 = 0;
uint8 constant POOL_TYPE_KODIAK_V3 = 1;
uint8 constant POOL_TYPE_WOOFI     = 2;
uint8 constant POOL_TYPE_BROWNFI   = 3;

interface IERC20 {
    function transfer(address to, uint256 amount) external returns (bool);
    function balanceOf(address account) external view returns (uint256);
    function approve(address spender, uint256 amount) external returns (bool);
}

interface IKodiakV3Pool {
    function flash(address recipient, uint256 amount0, uint256 amount1, bytes calldata data) external;
    function token0() external view returns (address);
    function token1() external view returns (address);
}

interface IKodiakV3SwapRouter {
    struct ExactInputSingleParams {
        address tokenIn;
        address tokenOut;
        uint24  fee;
        address recipient;
        uint256 deadline;
        uint256 amountIn;
        uint256 amountOutMinimum;
        uint160 sqrtPriceLimitX96;
    }
    function exactInputSingle(ExactInputSingleParams calldata params) external returns (uint256 amountOut);
}

interface IUniV2Pair {
    function swap(uint256 amount0Out, uint256 amount1Out, address to, bytes calldata data) external;
    function getReserves() external view returns (uint112 reserve0, uint112 reserve1, uint32 blockTimestampLast);
    function token0() external view returns (address);
}

interface IWooFiPool {
    function swap(
        address fromToken,
        address toToken,
        uint256 fromAmount,
        uint256 minToAmount,
        address to,
        address rebateTo
    ) external returns (uint256 realToAmount);
}

interface IBrownFiPool {
    function swap(
        address tokenIn,
        uint256 amountIn,
        uint256 amountOutMin,
        address to
    ) external returns (uint256 amountOut);
}

// ─────────────────────────────────────────────────────────────────────────────

contract ShrikeArb {

    // ── Immutables ────────────────────────────────────────────────────────────
    address public immutable owner;
    address public immutable profitWallet;
    address public immutable honeyToken;
    address public immutable v3Router;      // Kodiak V3 SwapRouter — passed as constructor arg

    // ── State ─────────────────────────────────────────────────────────────────
    uint256 private _unlocked    = 1;
    address private _pendingFlashPool;
    bool    public  paused;
    uint256 public  minProfit;

    mapping(address => bool) public approvedFlashPools;

    // ── Events ────────────────────────────────────────────────────────────────
    event ArbExecuted(
        string  indexed arbType,
        address indexed flashPool,
        uint256         flashAmount,
        uint256         netProfit,
        uint256         timestamp
    );
    event FlashPoolAdded(address indexed pool);
    event FlashPoolRemoved(address indexed pool);
    event MinProfitUpdated(uint256 oldValue, uint256 newValue);
    event Paused(address by);
    event Unpaused(address by);

    // ── Errors ────────────────────────────────────────────────────────────────
    error NotOwner();
    error DeadlineExpired();
    error InsufficientProfit(uint256 got, uint256 min);
    error NotApprovedFlashPool();
    error ContractPaused();
    error InvalidAmounts();
    error PoolAlreadyApproved();
    error PoolNotApproved();
    error Reentrancy();
    error UnsupportedPoolType(uint8 poolType);

    // ── Modifiers ─────────────────────────────────────────────────────────────
    modifier onlyOwner() {
        if (msg.sender != owner) revert NotOwner();
        _;
    }

    modifier notPaused() {
        if (paused) revert ContractPaused();
        _;
    }

    modifier notExpired(uint256 deadline) {
        if (block.timestamp > deadline) revert DeadlineExpired();
        _;
    }

    modifier nonReentrant() {
        if (_unlocked != 1) revert Reentrancy();
        _unlocked = 2;
        _;
        _unlocked = 1;
    }

    // ── Constructor ───────────────────────────────────────────────────────────
    // _v3Router: real Kodiak V3 SwapRouter address on Berachain mainnet.
    //   Look this up from Kodiak docs / deployment registry before deploying.
    //   Do NOT pass a placeholder — every V3 swap routes through this address.
    constructor(
        address _profitWallet,
        address _honeyToken,
        address _v3Router,
        address[] memory _flashPools,
        uint256 _minProfit
    ) {
        owner        = msg.sender;
        profitWallet = _profitWallet;
        honeyToken   = _honeyToken;
        v3Router     = _v3Router;
        minProfit    = _minProfit;

        for (uint256 i = 0; i < _flashPools.length; i++) {
            approvedFlashPools[_flashPools[i]] = true;
            emit FlashPoolAdded(_flashPools[i]);
        }
    }

    // ─────────────────────────────────────────────────────────────────────────
    // 2-Pool Arb
    // ─────────────────────────────────────────────────────────────────────────

    struct ArbParams {
        address flashPool;
        uint256 amount0;        // borrow token0 of flashPool (set to 0 to borrow token1)
        uint256 amount1;        // exactly one must be nonzero
        address buyPool;
        address sellPool;
        uint8   buyPoolType;
        uint8   sellPoolType;
        uint24  buyPoolFee;
        uint24  sellPoolFee;
        uint256 minProfit;
        uint256 deadline;
        // ── Explicit token path (required — no on-chain token discovery) ──────
        // flashToken: token borrowed from flashPool and repaid at end.
        // midToken:   intermediate token — output of buy leg, input of sell leg.
        address flashToken;
        address midToken;
    }

    function executeArb(ArbParams calldata p)
        external
        onlyOwner
        notPaused
        nonReentrant
        notExpired(p.deadline)
    {
        if (!approvedFlashPools[p.flashPool]) revert NotApprovedFlashPool();
        if ((p.amount0 == 0) == (p.amount1 == 0)) revert InvalidAmounts();
        // Only token0 borrows are supported; fee1 is always zero and repayAmt = borrowed + fee0.
        // Enforced here to prevent a silent under-repayment if amount1 were ever set.
        if (p.amount1 != 0) revert InvalidAmounts();

        bytes memory data = abi.encode(
            uint8(0),           // arbType = 2-pool
            p.buyPool, p.sellPool,
            p.minProfit, p.deadline,
            p.buyPoolType, p.sellPoolType,
            p.buyPoolFee, p.sellPoolFee,
            address(0), address(0), address(0),   // poolC / unused / unused
            uint8(0), uint24(0),                  // poolCType / poolCFee
            p.flashToken, p.midToken, address(0)  // token path (tokenC unused for 2-pool)
        );

        _pendingFlashPool = p.flashPool;
        IKodiakV3Pool(p.flashPool).flash(address(this), p.amount0, p.amount1, data);
        assert(_pendingFlashPool == address(0));
    }

    // ─────────────────────────────────────────────────────────────────────────
    // 3-Hop Arb
    // ─────────────────────────────────────────────────────────────────────────

    struct ThreeHopParams {
        address flashPool;
        uint256 amount0;
        uint256 amount1;
        address poolA;
        address poolB;
        address poolC;
        uint8   poolAType;
        uint8   poolBType;
        uint8   poolCType;
        uint24  poolAFee;
        uint24  poolBFee;
        uint24  poolCFee;
        uint256 minProfit;
        uint256 deadline;
        // ── Explicit token path ───────────────────────────────────────────────
        // tokenA: start/end token (circular — borrowed and repaid)
        // tokenB: token after pool A swap
        // tokenC: token after pool B swap (input to pool C, which outputs tokenA)
        address tokenA;
        address tokenB;
        address tokenC;
    }

    function executeArb3Hop(ThreeHopParams calldata p)
        external
        onlyOwner
        notPaused
        nonReentrant
        notExpired(p.deadline)
    {
        if (!approvedFlashPools[p.flashPool]) revert NotApprovedFlashPool();
        if ((p.amount0 == 0) == (p.amount1 == 0)) revert InvalidAmounts();
        if (p.amount1 != 0) revert InvalidAmounts();

        bytes memory data = abi.encode(
            uint8(1),           // arbType = 3-hop
            p.poolA, p.poolB,
            p.minProfit, p.deadline,
            p.poolAType, p.poolBType,
            p.poolAFee, p.poolBFee,
            p.poolC, address(0), address(0),
            p.poolCType, p.poolCFee,
            p.tokenA, p.tokenB, p.tokenC   // explicit token path
        );

        _pendingFlashPool = p.flashPool;
        IKodiakV3Pool(p.flashPool).flash(address(this), p.amount0, p.amount1, data);
        assert(_pendingFlashPool == address(0));
    }

    // ─────────────────────────────────────────────────────────────────────────
    // Kodiak V3 Flash Callback
    //
    // NOTE: This function intentionally does NOT carry nonReentrant.
    // Security maintained via _pendingFlashPool check + msg.sender whitelist.
    // ─────────────────────────────────────────────────────────────────────────

    function uniswapV3FlashCallback(
        uint256 fee0,
        uint256 /*fee1*/,
        bytes calldata data
    ) external {
        if (msg.sender != _pendingFlashPool) revert NotApprovedFlashPool();
        _pendingFlashPool = address(0);

        uint8 arbType = abi.decode(data[:32], (uint8));

        if (arbType == 0) {
            _handle2PoolCallback(fee0, data);
        } else {
            _handle3HopCallback(fee0, data);
        }
    }

    // ─────────────────────────────────────────────────────────────────────────
    // Internal: 2-Pool callback handler
    // ─────────────────────────────────────────────────────────────────────────

    function _handle2PoolCallback(uint256 fee0, bytes calldata data) internal {
        (
            /* arbType */,
            address buyPool,
            address sellPool,
            uint256 minProfitLocal,
            uint256 deadline,
            uint8   buyPoolType,
            uint8   sellPoolType,
            uint24  buyPoolFee,
            uint24  sellPoolFee,
            /* poolC */, /* unused */, /* unused */,
            /* poolCType */, /* poolCFee */,
            address flashToken,
            address midToken
            /* tokenC — unused for 2-pool */
        ) = abi.decode(data, (
            uint8, address, address, uint256, uint256,
            uint8, uint8, uint24, uint24,
            address, address, address, uint8, uint24,
            address, address, address
        ));

        if (block.timestamp > deadline) revert DeadlineExpired();

        uint256 borrowed = IERC20(flashToken).balanceOf(address(this));
        uint256 repayAmt = borrowed + fee0;

        // Step 1: Buy on buyPool (flashToken → midToken)
        uint256 bought   = _swap(buyPool,  flashToken, midToken,  borrowed, buyPoolType,  buyPoolFee,  deadline);

        // Step 2: Sell on sellPool (midToken → flashToken)
        uint256 proceeds = _swap(sellPool, midToken,  flashToken, bought,   sellPoolType, sellPoolFee, deadline);

        // Repay flash loan
        _safeTransfer(flashToken, msg.sender, repayAmt);

        if (proceeds <= repayAmt) revert InsufficientProfit(0, minProfitLocal);
        uint256 actualProfit = proceeds - repayAmt;
        if (actualProfit < minProfitLocal) revert InsufficientProfit(actualProfit, minProfitLocal);

        _safeTransfer(flashToken, profitWallet, actualProfit);

        emit ArbExecuted("2pool", msg.sender, borrowed, actualProfit, block.timestamp);
    }

    // ─────────────────────────────────────────────────────────────────────────
    // Internal: 3-Hop callback handler
    // ─────────────────────────────────────────────────────────────────────────

    function _handle3HopCallback(uint256 fee0, bytes calldata data) internal {
        (
            /* arbType */,
            address poolA,
            address poolB,
            uint256 minProfitLocal,
            uint256 deadline,
            uint8   aType,
            uint8   bType,
            uint24  aFee,
            uint24  bFee,
            address poolC,
            /* unused */, /* unused */,
            uint8   cType,
            uint24  cFee,
            address tokenA,
            address tokenB,
            address tokenC
        ) = abi.decode(data, (
            uint8, address, address, uint256, uint256,
            uint8, uint8, uint24, uint24,
            address, address, address, uint8, uint24,
            address, address, address
        ));

        if (block.timestamp > deadline) revert DeadlineExpired();

        uint256 borrowed = IERC20(tokenA).balanceOf(address(this));
        uint256 repayAmt = borrowed + fee0;

        // Hop A: tokenA → tokenB
        uint256 afterA = _swap(poolA, tokenA, tokenB, borrowed, aType, aFee, deadline);

        // Hop B: tokenB → tokenC
        uint256 afterB = _swap(poolB, tokenB, tokenC, afterA,   bType, bFee, deadline);

        // Hop C: tokenC → tokenA (circular)
        uint256 afterC = _swap(poolC, tokenC, tokenA, afterB,   cType, cFee, deadline);

        _safeTransfer(tokenA, msg.sender, repayAmt);

        if (afterC <= repayAmt) revert InsufficientProfit(0, minProfitLocal);
        uint256 profit = afterC - repayAmt;
        if (profit < minProfitLocal) revert InsufficientProfit(profit, minProfitLocal);

        _safeTransfer(tokenA, profitWallet, profit);

        emit ArbExecuted("3hop", msg.sender, borrowed, profit, block.timestamp);
    }

    // ─────────────────────────────────────────────────────────────────────────
    // Internal: Swap dispatcher
    // tokenOut is now passed explicitly — no on-chain token discovery needed.
    // ─────────────────────────────────────────────────────────────────────────

    function _swap(
        address pool,
        address tokenIn,
        address tokenOut,
        uint256 amountIn,
        uint8   poolType,
        uint24  fee,
        uint256 deadline
    ) internal returns (uint256 amountOut) {
        if (poolType == POOL_TYPE_KODIAK_V3) {
            return _swapV3(pool, tokenIn, tokenOut, amountIn, fee, deadline);
        } else if (poolType == POOL_TYPE_KODIAK_V2) {
            return _swapV2(pool, tokenIn, amountIn, fee);
        } else if (poolType == POOL_TYPE_WOOFI) {
            return _swapWooFi(pool, tokenIn, tokenOut, amountIn);
        } else if (poolType == POOL_TYPE_BROWNFI) {
            return _swapBrownFi(pool, tokenIn, amountIn);
        } else {
            revert UnsupportedPoolType(poolType);
        }
    }

    function _swapV3(
        address pool,
        address tokenIn,
        address tokenOut,   // explicit — no _otherToken() call
        uint256 amountIn,
        uint24  fee,
        uint256 deadline
    ) internal returns (uint256) {
        // pool param is unused by the router (routing is done by fee+tokens)
        // but kept for interface consistency / future direct-pool swaps
        (pool);
        _safeApprove(tokenIn, v3Router, amountIn);

        return IKodiakV3SwapRouter(v3Router).exactInputSingle(
            IKodiakV3SwapRouter.ExactInputSingleParams({
                tokenIn:           tokenIn,
                tokenOut:          tokenOut,
                fee:               fee,
                recipient:         address(this),
                deadline:          deadline,
                amountIn:          amountIn,
                amountOutMinimum:  0,   // Slippage delegated to minProfit guard in callback. Intentional.
                sqrtPriceLimitX96: 0
            })
        );
    }

    function _swapV2(
        address pool,
        address tokenIn,
        uint256 amountIn
    ) internal returns (uint256 amountOut) {
        _safeTransfer(tokenIn, pool, amountIn);

        IUniV2Pair pair    = IUniV2Pair(pool);
        (uint112 r0, uint112 r1,) = pair.getReserves();
        bool zeroForOne    = pair.token0() == tokenIn;

        if (zeroForOne) {
            amountOut = _getAmountOut(amountIn, r0, r1, 30);
            pair.swap(0, amountOut, address(this), "");
        } else {
            amountOut = _getAmountOut(amountIn, r1, r0, 30);
            pair.swap(amountOut, 0, address(this), "");
        }
    }

    function _swapWooFi(
        address pool,
        address tokenIn,
        address tokenOut,   // explicit — WooPP is multi-asset, no token0()/token1()
        uint256 amountIn
    ) internal returns (uint256) {
        _safeApprove(tokenIn, pool, amountIn);

        return IWooFiPool(pool).swap(
            tokenIn,
            tokenOut,
            amountIn,
            0,
            address(this),
            honeyToken
        );
    }

    function _swapBrownFi(
        address pool,
        address tokenIn,
        uint256 amountIn
    ) internal returns (uint256) {
        _safeApprove(tokenIn, pool, amountIn);

        return IBrownFiPool(pool).swap(
            tokenIn,
            amountIn,
            0,
            address(this)
        );
    }

    // ─────────────────────────────────────────────────────────────────────────
    // Math
    // ─────────────────────────────────────────────────────────────────────────

    function _getAmountOut(
        uint256 amountIn,
        uint256 reserveIn,
        uint256 reserveOut,
        uint256 feeBps
    ) internal pure returns (uint256) {
        uint256 amtInWithFee = amountIn * (10_000 - feeBps);
        uint256 num          = amtInWithFee * reserveOut;
        uint256 den          = reserveIn * 10_000 + amtInWithFee;
        return num / den;
    }

    // ─────────────────────────────────────────────────────────────────────────
    // Admin
    // ─────────────────────────────────────────────────────────────────────────

    function emergencyPause() external onlyOwner {
        paused = true;
        emit Paused(msg.sender);
    }

    function unpause() external onlyOwner {
        paused = false;
        emit Unpaused(msg.sender);
    }

    function addFlashPool(address pool) external onlyOwner {
        if (approvedFlashPools[pool]) revert PoolAlreadyApproved();
        approvedFlashPools[pool] = true;
        emit FlashPoolAdded(pool);
    }

    function removeFlashPool(address pool) external onlyOwner {
        if (!approvedFlashPools[pool]) revert PoolNotApproved();
        approvedFlashPools[pool] = false;
        emit FlashPoolRemoved(pool);
    }

    function updateMinProfit(uint256 newMin) external onlyOwner {
        emit MinProfitUpdated(minProfit, newMin);
        minProfit = newMin;
    }

    function rescueToken(address token) external onlyOwner {
        uint256 bal = IERC20(token).balanceOf(address(this));
        if (bal > 0) _safeTransfer(token, profitWallet, bal);
    }

    // ─────────────────────────────────────────────────────────────────────────
    // Internal: ERC20 safe wrappers
    // Reverts on false return value — guards against non-reverting ERC20s.
    // ─────────────────────────────────────────────────────────────────────────

    function _safeTransfer(address token, address to, uint256 amount) internal {
        bool ok = IERC20(token).transfer(to, amount);
        require(ok, "transfer failed");
    }

    function _safeApprove(address token, address spender, uint256 amount) internal {
        bool ok = IERC20(token).approve(spender, amount);
        require(ok, "approve failed");
    }
}
