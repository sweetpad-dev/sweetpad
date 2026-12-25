# SwiftPM's PIF of library products, of a root package and of a dependency

Product targets from `swift package --experimental-build-dylibs-as-frameworks dump-pif`
of Swift 6.4.2 on Linux, for one package with a resource bundle and automatic,
static and dynamic library products. `root.json` is the package dumped by
itself, `dependency.json` the same package under a root that depends on it.
Signatures are left out.
