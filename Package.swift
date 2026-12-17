// swift-tools-version: 5.10
import PackageDescription

let package = Package(
    name: "Meantime",
    platforms: [.macOS("26.0")],
    targets: [
        .executableTarget(name: "Meantime", path: "Sources")
    ]
)
