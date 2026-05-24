// SPDX-License-Identifier: MIT
pragma solidity ^0.8.24;

import {Test, console2} from "forge-std/Test.sol";
import {ShrikeArb} from "../src/ShrikeArb.sol";
import {MockERC20} from "./helpers/MockERC20.sol";
import {MockV3Pool} from "./helpers/MockV3Pool.sol";

contract ShrikeArbTest is Test {
    ShrikeArb arb;
    address   owner        = address(this);
    address   profitWallet = makeAddr("profitWallet");
    address   attacker     = makeAddr("attacker");
    // Dummy v3Router — tests that don't execute swaps just need a non-zero addr
    address   v3Router     = makeAddr("v3Router");

    MockERC20  honey;
    MockERC20  usdc;
    MockV3Pool flashPool;
    MockV3Pool buyPool;
    MockV3Pool sellPool;

    // Helper: build a minimal valid ArbParams struct (v2.3 — includes token path)
    function _params(uint256 deadline) internal view returns (ShrikeArb.ArbParams memory) {
        return ShrikeArb.ArbParams({
            flashPool:    address(flashPool),
            amount0:      1e18,
            amount1:      0,
            buyPool:      address(buyPool),
            sellPool:     address(sellPool),
            buyPoolType:  1,    // KodiakV3
            sellPoolType: 1,
            buyPoolFee:   500,
            sellPoolFee:  500,
            minProfit:    0,
            deadline:     deadline,
            flashToken:   address(honey),
            midToken:     address(usdc)
        });
    }

    function setUp() public {
        honey     = new MockERC20("HONEY", "HONEY", 18);
        usdc      = new MockERC20("USDC",  "USDC",  6);
        flashPool = new MockV3Pool(address(honey), address(usdc));
        buyPool   = new MockV3Pool(address(honey), address(usdc));
        sellPool  = new MockV3Pool(address(honey), address(usdc));

        address[] memory pools = new address[](1);
        pools[0] = address(flashPool);

        // v2.3 constructor: profitWallet, honeyToken, v3Router, flashPools, minProfit
        arb = new ShrikeArb(
            profitWallet,
            address(honey),
            v3Router,
            pools,
            1e15    // 0.001 HONEY minimum profit
        );
    }

    // ── Immutables / constructor ───────────────────────────────────────────────

    function test_constructor_sets_immutables() public view {
        assertEq(arb.owner(),        owner);
        assertEq(arb.profitWallet(), profitWallet);
        assertEq(arb.honeyToken(),   address(honey));
        assertEq(arb.v3Router(),     v3Router);
        assertEq(arb.minProfit(),    1e15);
        assertTrue(arb.approvedFlashPools(address(flashPool)));
    }

    function testFuzz_owner_is_deployer(address pw) public {
        vm.assume(pw != address(0));
        address[] memory empty = new address[](0);
        ShrikeArb a = new ShrikeArb(pw, address(honey), v3Router, empty, 0);
        assertEq(a.owner(), address(this));
        assertEq(a.profitWallet(), pw);
        assertEq(a.v3Router(), v3Router);
    }

    // ── Access control ────────────────────────────────────────────────────────

    function test_only_owner_can_execute() public {
        vm.prank(attacker);
        vm.expectRevert(ShrikeArb.NotOwner.selector);
        arb.executeArb(_params(block.timestamp + 60));
    }

    function test_only_owner_can_execute_3hop() public {
        ShrikeArb.ThreeHopParams memory p = ShrikeArb.ThreeHopParams({
            flashPool: address(flashPool),
            amount0:   1e18, amount1: 0,
            poolA: address(buyPool), poolB: address(sellPool), poolC: address(sellPool),
            poolAType: 1, poolBType: 1, poolCType: 1,
            poolAFee: 500, poolBFee: 500, poolCFee: 500,
            minProfit: 0, deadline: block.timestamp + 60,
            tokenA: address(honey), tokenB: address(usdc), tokenC: address(usdc)
        });
        vm.prank(attacker);
        vm.expectRevert(ShrikeArb.NotOwner.selector);
        arb.executeArb3Hop(p);
    }

    function test_only_owner_can_pause() public {
        vm.prank(attacker);
        vm.expectRevert(ShrikeArb.NotOwner.selector);
        arb.emergencyPause();
    }

    function test_only_owner_can_unpause() public {
        arb.emergencyPause();
        vm.prank(attacker);
        vm.expectRevert(ShrikeArb.NotOwner.selector);
        arb.unpause();
    }

    // ── Pause mechanics ───────────────────────────────────────────────────────

    function test_paused_reverts_execute() public {
        arb.emergencyPause();
        assertTrue(arb.paused());
        vm.expectRevert(ShrikeArb.ContractPaused.selector);
        arb.executeArb(_params(block.timestamp + 60));
    }

    function test_unpause_resumes() public {
        arb.emergencyPause();
        arb.unpause();
        assertFalse(arb.paused());
    }

    // ── Deadline ──────────────────────────────────────────────────────────────

    function test_expired_deadline_reverts() public {
        vm.expectRevert(ShrikeArb.DeadlineExpired.selector);
        arb.executeArb(_params(block.timestamp - 1));
    }

    // ── Invalid amounts ───────────────────────────────────────────────────────

    function test_both_zero_amounts_revert() public {
        ShrikeArb.ArbParams memory p = _params(block.timestamp + 60);
        p.amount0 = 0;
        p.amount1 = 0;
        vm.expectRevert(ShrikeArb.InvalidAmounts.selector);
        arb.executeArb(p);
    }

    function test_both_nonzero_amounts_revert() public {
        ShrikeArb.ArbParams memory p = _params(block.timestamp + 60);
        p.amount0 = 1e18;
        p.amount1 = 1e6;
        vm.expectRevert(ShrikeArb.InvalidAmounts.selector);
        arb.executeArb(p);
    }

    // ── Flash pool whitelist ──────────────────────────────────────────────────

    function test_unapproved_flash_pool_reverts() public {
        ShrikeArb.ArbParams memory p = _params(block.timestamp + 60);
        p.flashPool = makeAddr("unapprovedPool");
        vm.expectRevert(ShrikeArb.NotApprovedFlashPool.selector);
        arb.executeArb(p);
    }

    function test_ownerCanAddAndRemovePool() public {
        address newPool = makeAddr("newPool");
        assertFalse(arb.approvedFlashPools(newPool));

        arb.addFlashPool(newPool);
        assertTrue(arb.approvedFlashPools(newPool));

        arb.removeFlashPool(newPool);
        assertFalse(arb.approvedFlashPools(newPool));
    }

    function test_addPool_only_owner() public {
        vm.prank(attacker);
        vm.expectRevert(ShrikeArb.NotOwner.selector);
        arb.addFlashPool(makeAddr("pool"));
    }

    function test_removePool_only_owner() public {
        vm.prank(attacker);
        vm.expectRevert(ShrikeArb.NotOwner.selector);
        arb.removeFlashPool(address(flashPool));
    }

    function test_add_duplicate_pool_reverts() public {
        vm.expectRevert(ShrikeArb.PoolAlreadyApproved.selector);
        arb.addFlashPool(address(flashPool));
    }

    function test_remove_unapproved_pool_reverts() public {
        vm.expectRevert(ShrikeArb.PoolNotApproved.selector);
        arb.removeFlashPool(makeAddr("unknown"));
    }

    // ── Callback authentication ───────────────────────────────────────────────

    function test_callback_rejects_non_flash_pool() public {
        vm.prank(attacker);
        vm.expectRevert(ShrikeArb.NotApprovedFlashPool.selector);
        arb.uniswapV3FlashCallback(0, 0, bytes(""));
    }

    function test_callback_rejects_wrong_pool_even_if_approved() public {
        address secondPool = makeAddr("secondPool");
        arb.addFlashPool(secondPool);
        vm.prank(secondPool);
        vm.expectRevert(ShrikeArb.NotApprovedFlashPool.selector);
        arb.uniswapV3FlashCallback(0, 0, bytes(""));
    }

    // ── minProfit ─────────────────────────────────────────────────────────────

    function test_update_min_profit() public {
        arb.updateMinProfit(5e15);
        assertEq(arb.minProfit(), 5e15);
    }

    function test_update_min_profit_only_owner() public {
        vm.prank(attacker);
        vm.expectRevert(ShrikeArb.NotOwner.selector);
        arb.updateMinProfit(0);
    }

    // ── rescueToken ───────────────────────────────────────────────────────────

    function test_rescue_sends_full_balance_to_profit_wallet() public {
        honey.mint(address(arb), 500e18);
        uint256 before = honey.balanceOf(profitWallet);
        arb.rescueToken(address(honey));
        assertEq(honey.balanceOf(profitWallet) - before, 500e18);
        assertEq(honey.balanceOf(address(arb)), 0);
    }

    function test_rescue_only_owner() public {
        honey.mint(address(arb), 1e18);
        vm.prank(attacker);
        vm.expectRevert(ShrikeArb.NotOwner.selector);
        arb.rescueToken(address(honey));
    }

    function test_rescue_zero_balance_is_noop() public {
        arb.rescueToken(address(honey));
        assertEq(honey.balanceOf(profitWallet), 0);
    }

    // ── No native ETH ─────────────────────────────────────────────────────────

    function test_rejects_eth() public {
        vm.deal(address(this), 1 ether);
        (bool success,) = address(arb).call{value: 1 ether}("");
        assertFalse(success);
    }
}
