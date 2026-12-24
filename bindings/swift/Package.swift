// swift-tools-version: 6.0
import PackageDescription

let package = Package(
    name: "ForgeCueFFI",
    platforms: [
        .macOS(.v15),
    ],
    products: [
        .library(
            name: "ForgeCueFFI",
            targets: ["ForgeCueFFI"]
        ),
    ],
    targets: [
        .binaryTarget(
            name: "ForgeCueFFIBinary",
            path: "Frameworks/ForgeCueFFI.xcframework"
        ),
        .target(
            name: "ForgeCueFFI",
            dependencies: ["ForgeCueFFIBinary"],
            path: "Sources/ForgeCueFFI",
            swiftSettings: [
                .swiftLanguageMode(.v5),
            ],
            linkerSettings: [
                .linkedFramework("Security"),
                .linkedFramework("SystemConfiguration"),
                .linkedFramework("CoreFoundation"),
            ]
        ),
        .testTarget(
            name: "ForgeCueFFITests",
            dependencies: ["ForgeCueFFI"],
            path: "Tests/ForgeCueFFITests"
        ),
    ]
)
