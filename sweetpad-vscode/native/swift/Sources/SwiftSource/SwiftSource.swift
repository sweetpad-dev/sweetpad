import SwiftParser
import SwiftSyntax

/// What a declaration passed to `EmitDeclaration` is. Mirrored in `../../../src/swift_source.rs`.
enum DeclarationKind: UInt8 {
  case classDeclaration = 0
  case extensionDeclaration = 1
  /// A test method of the last class or extension emitted.
  case testMethod = 2
  /// The types around the next class emitted, outermost first. An actor counts as a class.
  case enclosingClass = 3
  case enclosingStruct = 4
  case enclosingEnum = 5
  /// The types around the next suite or test function emitted, outermost first.
  case suiteComponent = 6
  /// A type that can hold Swift Testing tests, whether or not it does.
  case suite = 7
  /// A function with the `@Test` attribute. Its name has the argument labels, as in `adds(_:to:)`.
  case testFunction = 8
}

/// Receives one declaration: the caller's context, the kind, the name, a detail (empty when there is none)
/// and the UTF-8 offset of the declaration's keyword. The detail is the superclass of a class, and the
/// display name of a suite or a test function. Strings are UTF-8 and last for the call only.
public typealias EmitDeclaration =
  @convention(c) (
    _ context: UnsafeMutableRawPointer?,
    _ kind: UInt8,
    _ name: UnsafePointer<UInt8>?, _ nameLength: Int,
    _ detail: UnsafePointer<UInt8>?, _ detailLength: Int,
    _ offset: Int
  ) -> Void

/// Parses `source` and emits its classes and extensions, each followed by the test methods in its body, and
/// what Swift Testing can run.
@_cdecl("sweetpad_swift_declarations")
public func swiftDeclarations(
  source: UnsafePointer<UInt8>?,
  length: Int,
  context: UnsafeMutableRawPointer?,
  emit: EmitDeclaration
) {
  let tree = Parser.parse(source: UnsafeBufferPointer(start: source, count: length))
  let visitor = DeclarationVisitor { kind, name, detail, offset in
    var name = name
    var detail = detail ?? ""
    name.withUTF8 { name in
      detail.withUTF8 { detail in
        emit(context, kind.rawValue, name.baseAddress, name.count, detail.baseAddress, detail.count, offset)
      }
    }
  }
  visitor.walk(tree)
}

private final class DeclarationVisitor: SyntaxVisitor {
  typealias Emit = (_ kind: DeclarationKind, _ name: String, _ detail: String?, _ offset: Int) -> Void

  private let emit: Emit
  /// The modules the file has imported so far. Imports come before the declarations that need them.
  private var importedModules: Set<String> = []

  init(emit: @escaping Emit) {
    self.emit = emit
    super.init(viewMode: .sourceAccurate)
  }

  override func visit(_ node: ImportDeclSyntax) -> SyntaxVisitorContinueKind {
    if let module = node.path.first {
      importedModules.insert(module.name.identifierText)
    }
    return .skipChildren
  }

  override func visit(_ node: ClassDeclSyntax) -> SyntaxVisitorContinueKind {
    emitEnclosingTypes(of: node)
    // Swift requires the superclass to come first. Anything after it is a protocol.
    let superclass = (node.inheritanceClause?.inheritedTypes.first?.type).flatMap(unqualifiedName)
    emit(.classDeclaration, node.name.identifierText, superclass, node.classKeyword.offset)
    emitTestMethods(in: node.memberBlock.members)
    emitSuite(node, name: node.name, keyword: node.classKeyword)
    return .visitChildren
  }

  override func visit(_ node: StructDeclSyntax) -> SyntaxVisitorContinueKind {
    emitSuite(node, name: node.name, keyword: node.structKeyword)
    return .visitChildren
  }

  override func visit(_ node: EnumDeclSyntax) -> SyntaxVisitorContinueKind {
    emitSuite(node, name: node.name, keyword: node.enumKeyword)
    return .visitChildren
  }

  override func visit(_ node: ActorDeclSyntax) -> SyntaxVisitorContinueKind {
    emitSuite(node, name: node.name, keyword: node.actorKeyword)
    return .visitChildren
  }

  override func visit(_ node: FunctionDeclSyntax) -> SyntaxVisitorContinueKind {
    if let attribute = node.attributes.first(named: "Test") {
      emitSuiteComponents(around: node)
      emit(.testFunction, node.nameWithLabels, attribute.displayName, node.funcKeyword.offset)
    }
    return .skipChildren
  }

  override func visit(_ node: ExtensionDeclSyntax) -> SyntaxVisitorContinueKind {
    guard let name = unqualifiedName(node.extendedType) else {
      return .visitChildren
    }
    emit(.extensionDeclaration, name, nil, node.extensionKeyword.offset)
    emitTestMethods(in: node.memberBlock.members)
    return .visitChildren
  }

  private func emitEnclosingTypes(of node: ClassDeclSyntax) {
    var types: [(kind: DeclarationKind, name: TokenSyntax)] = []
    var parent = node.parent
    while let current = parent {
      if let type = current.as(ClassDeclSyntax.self) {
        types.append((.enclosingClass, type.name))
      } else if let type = current.as(ActorDeclSyntax.self) {
        types.append((.enclosingClass, type.name))
      } else if let type = current.as(StructDeclSyntax.self) {
        types.append((.enclosingStruct, type.name))
      } else if let type = current.as(EnumDeclSyntax.self) {
        types.append((.enclosingEnum, type.name))
      }
      parent = current.parent
    }
    for (kind, name) in types.reversed() {
      emit(kind, name.identifierText, nil, name.offset)
    }
  }

  private func emitSuite(_ node: some DeclSyntaxProtocol & WithAttributesSyntax, name: TokenSyntax, keyword: TokenSyntax) {
    emitSuiteComponents(around: node)
    emit(.suite, name.identifierText, node.attributes.first(named: "Suite")?.displayName, keyword.offset)
  }

  /// An extension stands for the type it extends, with the types that one is written as nested in.
  private func emitSuiteComponents(around node: some DeclSyntaxProtocol) {
    var components: [TokenSyntax] = []
    var parent = node.parent
    while let current = parent {
      if let type = current.as(ExtensionDeclSyntax.self) {
        var extended: TypeSyntax? = type.extendedType
        while let member = extended?.as(MemberTypeSyntax.self) {
          components.append(member.name)
          extended = member.baseType
        }
        if let identifier = extended?.as(IdentifierTypeSyntax.self) {
          // `extension Kit.Model` extends `Model` when `Kit` is a module
          let isModule =
            type.extendedType.is(MemberTypeSyntax.self) && importedModules.contains(identifier.name.identifierText)
          if !isModule {
            components.append(identifier.name)
          }
        }
      } else if let type = current.asProtocol(NamedDeclSyntax.self), current.isProtocol(DeclGroupSyntax.self) {
        components.append(type.name)
      }
      parent = current.parent
    }
    for name in components.reversed() {
      emit(.suiteComponent, name.identifierText, nil, name.offset)
    }
  }

  // No declaration that matters here sits inside a body, and skipping them is most of the walk.
  override func visit(_ node: CodeBlockSyntax) -> SyntaxVisitorContinueKind { .skipChildren }
  override func visit(_ node: ClosureExprSyntax) -> SyntaxVisitorContinueKind { .skipChildren }

  private func emitTestMethods(in members: MemberBlockItemListSyntax) {
    for member in members {
      if let function = member.decl.as(FunctionDeclSyntax.self) {
        if function.isXCTestMethod {
          emit(.testMethod, function.name.identifierText, nil, function.funcKeyword.offset)
        }
      } else if let conditional = member.decl.as(IfConfigDeclSyntax.self) {
        // Which branch is active depends on build settings, so take them all.
        for clause in conditional.clauses {
          if case .decls(let members) = clause.elements {
            emitTestMethods(in: members)
          }
        }
      }
    }
  }
}

extension FunctionDeclSyntax {
  /// Whether XCTest runs this as a test: a `test…` instance method it can see, with no parameters or result.
  fileprivate var isXCTestMethod: Bool {
    guard name.identifierText.hasPrefix("test"),
      genericParameterClause == nil,
      signature.parameterClause.parameters.isEmpty
    else {
      return false
    }
    if let result = signature.returnClause?.type.trimmedDescription, result != "Void", result != "()" {
      return false
    }
    return !modifiers.contains { modifier in
      switch modifier.name.tokenKind {
      case .keyword(.static), .keyword(.class), .keyword(.private), .keyword(.fileprivate): true
      default: false
      }
    }
  }
}

extension FunctionDeclSyntax {
  /// The name as Swift Testing has it: `adds(_:to:)`.
  fileprivate var nameWithLabels: String {
    let labels = signature.parameterClause.parameters.map { "\($0.firstName.identifierText):" }
    return "\(name.identifierText)(\(labels.joined()))"
  }
}

extension AttributeListSyntax {
  /// The attribute called `name`, with or without the module in front.
  fileprivate func first(named name: String) -> AttributeSyntax? {
    lazy.compactMap { $0.as(AttributeSyntax.self) }.first { unqualifiedName($0.attributeName) == name }
  }
}

extension AttributeSyntax {
  /// The name given to a test or a suite, as in `@Test("Adds numbers")`.
  fileprivate var displayName: String? {
    guard let argument = arguments?.as(LabeledExprListSyntax.self)?.first, argument.label == nil else {
      return nil
    }
    return argument.expression.as(StringLiteralExprSyntax.self)?.representedLiteralValue
  }
}

extension TokenSyntax {
  fileprivate var offset: Int { positionAfterSkippingLeadingTrivia.utf8Offset }

  /// The name without the backticks that let it be a keyword. They are part of a raw identifier, such as
  /// `` `adds two numbers` ``, in what Xcode calls a test too.
  fileprivate var identifierText: String {
    let name = identifier?.name ?? text
    let isPlain = name.first?.isNumber == false && name.allSatisfy { $0.isLetter || $0.isNumber || $0 == "_" }
    return text.hasPrefix("`") && !isPlain ? text : name
  }
}

/// `XCTestCase` for `XCTest.XCTestCase`, `Base` for `Base<Int>`. Nil for a type that isn't a plain name.
private func unqualifiedName(_ type: TypeSyntax) -> String? {
  if let type = type.as(IdentifierTypeSyntax.self) {
    return type.name.identifierText
  }
  if let type = type.as(MemberTypeSyntax.self) {
    return type.name.identifierText
  }
  if let type = type.as(AttributedTypeSyntax.self) {
    return unqualifiedName(type.baseType)
  }
  return nil
}
