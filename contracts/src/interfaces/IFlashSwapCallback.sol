// SPDX-License-Identifier: MIT
pragma solidity ^0.8.20;

/// @title IFlashSwapCallback
/// @notice Callback interface for Kodiak V3 flash swaps
interface IFlashSwapCallback {
    /// @notice Called by the flash-lending pool after it sends tokens.
    ///         Must repay principal + fee before returning.
    /// @param amount0Delta Amount of token0 owed (negative = received)
    /// @param amount1Delta Amount of token1 owed (negative = received)
    /// @param data         Arbitrary data passed from executeArb()
    function uniswapV3FlashCallback(
        int256 amount0Delta,
        int256 amount1Delta,
        bytes  calldata data
    ) external;
}
