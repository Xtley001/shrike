// SPDX-License-Identifier: MIT
pragma solidity ^0.8.20;

import {MockERC20} from "./MockERC20.sol";

/// @dev Minimal V3 pool mock — records swap calls, does not simulate price curves
contract MockV3Pool {
    address public token0;
    address public token1;
    uint24  public fee = 500;

    uint160 public sqrtPriceX96 = 79228162514264337593543950336; // 1:1 price
    int24   public tick         = 0;
    uint128 public liq          = 1_000_000e18;

    bool    public swapCalled;
    int256  public lastAmount0;
    int256  public lastAmount1;

    constructor(address _t0, address _t1) {
        token0 = _t0;
        token1 = _t1;
    }

    function slot0() external view returns (
        uint160, int24, uint16, uint16, uint16, uint8, bool
    ) {
        return (sqrtPriceX96, tick, 0, 1, 1, 0, true);
    }

    function liquidity() external view returns (uint128) {
        return liq;
    }

    /// @dev Stub: records the call. Does not transfer tokens.
    function swap(
        address,
        bool,
        int256  amountSpecified,
        uint160,
        bytes calldata
    ) external returns (int256 amount0, int256 amount1) {
        swapCalled   = true;
        lastAmount0  = amountSpecified;
        lastAmount1  = -amountSpecified; // equal swap for test simplicity
        return (lastAmount0, lastAmount1);
    }
}

/// @dev Minimal V2 pair mock
contract MockV2Pair {
    address public token0;
    address public token1;

    uint112 public reserve0 = 1_000_000e18;
    uint112 public reserve1 = 1_000_000e18;

    bool public swapCalled;

    constructor(address _t0, address _t1) {
        token0 = _t0;
        token1 = _t1;
    }

    function getReserves() external view returns (uint112 r0, uint112 r1, uint32 ts) {
        return (reserve0, reserve1, uint32(block.timestamp));
    }

    function swap(uint256, uint256, address, bytes calldata) external {
        swapCalled = true;
    }
}
