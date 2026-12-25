import UIKit

func resourceBundle(_ name: String) -> Bundle {
    guard let url = Bundle.main.url(forResource: name, withExtension: "bundle"),
          let bundle = Bundle(url: url) else { fatalError("Missing \(name) bundle") }
    return bundle
}

@main final class App: UIResponder, UIApplicationDelegate {
    func application(_ application: UIApplication, configurationForConnecting session: UISceneSession,
                     options: UIScene.ConnectionOptions) -> UISceneConfiguration {
        let config = UISceneConfiguration(name: nil, sessionRole: session.role)
        config.delegateClass = Scene.self
        return config
    }
}

final class Scene: UIResponder, UIWindowSceneDelegate {
    var window: UIWindow?

    func scene(_ scene: UIScene, willConnectTo session: UISceneSession, options: UIScene.ConnectionOptions) {
        guard let scene = scene as? UIWindowScene else { return }
        let window = UIWindow(windowScene: scene)
        let controller = UIViewController()
        window.rootViewController = controller
        self.window = window
        window.makeKeyAndVisible()
        DispatchQueue.main.async {
            guard #available(iOS 17.0, *) else { fatalError("Resource probes need an iOS 17 or newer simulator") }
            let linux = resourceBundle("LinuxVariants"), xcode = resourceBundle("XcodeVariants")
            for bundle in [xcode, linux] {
                checkResourceVariants(in: bundle)
                checkConstraintPrecedence(in: bundle, on: controller)
            }
            checkImageDirections(linux: linux, xcode: xcode, on: controller)
            checkInterfaceFixtures(linux: resourceBundle("LinuxSlots"), xcode: resourceBundle("XcodeSlots"), on: controller)
            checkPDFMasks(linux: resourceBundle("LinuxPDFMasks"), xcode: resourceBundle("XcodePDFMasks"))
            checkLayeredSymbol(linux: resourceBundle("LinuxSymbols"), xcode: resourceBundle("XcodeSymbols"))
            print("Resource fixtures passed")
            #if COMAPS
            checkCoMapsResources(on: controller)
            #endif
            fflush(stdout)
            exit(0)
        }
    }
}
