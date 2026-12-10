// swift-tools-version: 6.2
import PackageDescription

let package = Package(
    name: "MeshlinkKit",
    platforms: [
        .macOS(.v15),
        .iOS(.v17),
    ],
    products: [
        .library(name: "MeshlinkKit", targets: ["MeshlinkKit"]),
        .executable(name: "meshlink-swift-probe", targets: ["MeshlinkProbe"]),
    ],
    targets: [
        .target(
            name: "MeshlinkKit",
            swiftSettings: [.swiftLanguageMode(.v5)]
        ),
        .executableTarget(
            name: "MeshlinkProbe",
            dependencies: ["MeshlinkKit"],
            swiftSettings: [.swiftLanguageMode(.v5)]
        ),
        .testTarget(
            name: "MeshlinkKitTests",
            dependencies: ["MeshlinkKit"],
            swiftSettings: [.swiftLanguageMode(.v5)]
        ),
    ]
)
