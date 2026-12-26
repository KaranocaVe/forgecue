// swift-tools-version: 6.0
import PackageDescription

let package = Package(
    name: "ForgeCueMacOS",
    defaultLocalization: "en",
    platforms: [
        .macOS(.v15),
    ],
    products: [
        .library(
            name: "ForgeCueAppCore",
            targets: ["ForgeCueAppCore"]
        ),
        .executable(
            name: "ForgeCue",
            targets: ["ForgeCue"]
        ),
    ],
    dependencies: [
        .package(path: "../../bindings/swift"),
        .package(url: "https://github.com/sparkle-project/Sparkle", exact: "2.11.1"),
    ],
    targets: [
        .target(
            name: "ForgeCueAppCore",
            dependencies: [
                .product(name: "ForgeCueFFI", package: "swift"),
                .product(name: "Sparkle", package: "Sparkle"),
            ],
            path: "Sources/ForgeCueAppCore",
            resources: [
                .process("Resources"),
            ],
            linkerSettings: [
                .linkedFramework("AppKit"),
                .linkedFramework("SwiftUI"),
                .linkedFramework("UserNotifications"),
                .linkedFramework("ServiceManagement"),
                .linkedFramework("Network"),
                .linkedFramework("Carbon"),
                .linkedFramework("Security"),
            ]
        ),
        .executableTarget(
            name: "ForgeCue",
            dependencies: ["ForgeCueAppCore"],
            path: "Sources/ForgeCue"
        ),
        .testTarget(
            name: "ForgeCueAppTests",
            dependencies: [
                "ForgeCueAppCore",
                .product(name: "ForgeCueFFI", package: "swift"),
            ],
            path: "Tests/ForgeCueAppTests"
        ),
    ]
)
