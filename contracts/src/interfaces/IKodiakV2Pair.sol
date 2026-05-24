// SPDX-License-Identifier: MIT
pragma solidity ^0.8.20;

/// @title IKodiakV2Pair
/// @notice Minimal interface for Kodiak V2 (constant-product) pairs
interface IKodiakV2Pair {
    function swap(
        uint256 amount0Out,
        uint256 amount1Out,
        address to,
        bytes   calldata data
    ) external;

    function getReserves() external view returns (
        uint112 reserve0,
        uint112 reserve1,
        uint32  blockTimestampLast
    );

    function token0() external view returns (address);
    function token1() external view returns (address);
}
