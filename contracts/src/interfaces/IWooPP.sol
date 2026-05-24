// SPDX-License-Identifier: MIT
pragma solidity ^0.8.20;

/// @title IWooPP
/// @notice Interface for WOOFi Permissionless Pool
interface IWooPP {
    /// @notice Swap fromToken → toToken, delivering toAmount to recipient
    /// @param fromToken  Token being sold
    /// @param toToken    Token being bought
    /// @param fromAmount Amount of fromToken to sell
    /// @param minToAmount Minimum acceptable output (slippage guard)
    /// @param to         Recipient of toToken
    /// @param rebateTo   Address receiving any WOO rebate (use address(0) to skip)
    function swap(
        address fromToken,
        address toToken,
        uint256 fromAmount,
        uint256 minToAmount,
        address to,
        address rebateTo
    ) external returns (uint256 realToAmount);

    /// @notice Read-only quote — no state changes
    function tryQuery(
        address fromToken,
        address toToken,
        uint256 fromAmount
    ) external view returns (uint256 toAmount);
}
