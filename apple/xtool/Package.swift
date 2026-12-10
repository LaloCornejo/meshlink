// swift-tools-version: 6.0
import PackageDescription

let package = Package(
    name: "Meshlink",
    platforms: [
        .iOS(.v17),
    ],
    products: [
        .library(name: "Meshlink", targets: ["Meshlink"]),
    ],
    dependencies: [
        .package(path: ".."),
    ],
    targets: [
        .target(
            name: "Meshlink",
            dependencies: [
                .product(name: "MeshlinkKit", package: "apple"),
            ],
            path: "Sources/Meshlink",
            swiftSettings: [.swiftLanguageMode(.v5)]
        ),
    ]
)
