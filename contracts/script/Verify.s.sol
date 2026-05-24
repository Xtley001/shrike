// SPDX-License-Identifier: MIT
pragma solidity ^0.8.20;

// Audit §22 / §2.1: Verify.s.sol was missing — required for post-deploy contract verification.
import {Script, console2} from "forge-std/Script.sol";

contract Verify is Script {
    function run() external view {
        address arb = vm.envAddress("ARB_CONTRACT_ADDRESS");
        console2.log("Verifying ShrikeArb at:", arb);
        console2.log("Run:");
        console2.log(
            "  forge verify-contract",
            arb,
            "src/ShrikeArb.sol:ShrikeArb",
            "--chain berachain"
        );
    }
}
