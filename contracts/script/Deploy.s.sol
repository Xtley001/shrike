// SPDX-License-Identifier: MIT
pragma solidity ^0.8.24;

// ─────────────────────────────────────────────────────────────────────────────
// SHRIKE — Deployment Script  v2.3
//
// BEFORE RUNNING:
//   1. Look up the real Kodiak V3 SwapRouter address from Kodiak docs /
//      their deployment registry on Berachain mainnet (chain ID 80094).
//   2. Set KODIAK_V3_ROUTER in contracts/.env (see contracts/.env.example).
//   3. Verify the address routes V3 swaps correctly on a fork before
//      broadcasting to mainnet.
//
// Usage:
//   forge script script/Deploy.s.sol \
//     --rpc-url $BERACHAIN_HTTP_URL \
//     --broadcast \
//     --verify \
//     --chain berachain
// ─────────────────────────────────────────────────────────────────────────────

import {Script, console2} from "forge-std/Script.sol";
import {ShrikeArb} from "../src/ShrikeArb.sol";

contract Deploy is Script {
    function run() external {
        uint256 deployerKey  = vm.envUint("DEPLOYER_PRIVATE_KEY");
        address profitWallet = vm.envAddress("PROFIT_WALLET_ADDRESS");
        address honeyToken   = vm.envAddress("HONEY_TOKEN");
        address v3Router     = vm.envAddress("KODIAK_V3_ROUTER");
        address bexVault     = vm.envAddress("BEX_VAULT");
        uint256 minProfit    = vm.envUint("MIN_PROFIT_HONEY_WEI");

        // Flash pool whitelist — only these Kodiak V3 pools may call the flash callback
        address[] memory flashPools = new address[](3);
        flashPools[0] = vm.envAddress("HONEY_USDC_POOL");
        flashPools[1] = vm.envAddress("HONEY_WETH_POOL");
        flashPools[2] = vm.envAddress("WBTC_HONEY_POOL");

        vm.startBroadcast(deployerKey);

        ShrikeArb arb = new ShrikeArb(
            profitWallet,
            honeyToken,
            v3Router,
            bexVault,
            flashPools,
            minProfit
        );

        console2.log("ShrikeArb deployed at:", address(arb));
        console2.log("  owner:        ", arb.owner());
        console2.log("  profitWallet: ", arb.profitWallet());
        console2.log("  honeyToken:   ", arb.honeyToken());
        console2.log("  v3Router:     ", arb.v3Router());
        console2.log("  minProfit:    ", arb.minProfit());
        console2.log("");
        console2.log("NEXT STEPS:");
        console2.log("  1. Add ARB_CONTRACT_ADDRESS to .env");
        console2.log("  2. Verify: forge verify-contract <address> src/ShrikeArb.sol:ShrikeArb --chain berachain");
        console2.log("  3. Fund executor wallet with BERA for gas");

        vm.stopBroadcast();
    }
}
