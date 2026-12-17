// swift-tools-version: 5.10
import PackageDescription

let package = Package(
    name: "Meantime",
    platforms: [.macOS("26.0")],
    // Tests/check.py and render-undo.py drop the two Sparkle lines: keep each on one line
    dependencies: [.package(url: "https://github.com/sparkle-project/Sparkle", from: "2.11.0")],
    targets: [
        .executableTarget(
            name: "Meantime",
            dependencies: [.product(name: "Sparkle", package: "Sparkle")],
            path: "Sources",
            // Sparkle.framework: in Contents/Frameworks of the app (build.sh), beside the bare executable for --check
            linkerSettings: [.unsafeFlags(["-Xlinker", "-rpath", "-Xlinker", "@loader_path/../Frameworks",
                                           "-Xlinker", "-rpath", "-Xlinker", "@loader_path"])]
        )
    ]
)
