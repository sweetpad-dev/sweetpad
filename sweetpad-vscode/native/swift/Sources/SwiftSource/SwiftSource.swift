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
}

/// Receives one declaration: the caller's context, the kind, the name, the superclass (empty when there
/// is none) and the UTF-8 offset of the declaration's keyword. Strings are UTF-8 and last for the call only.
public typealias EmitDeclaration =
  @convention(c) (
    _ context: UnsafeMutableRawPointer?,
    _ kind: UInt8,
    _ name: UnsafePointer<UInt8>?, _ nameLength: Int,
    _ superclass: UnsafePointer<UInt8>?, _ superclassLength: Int,
    _ offset: Int
  ) -> Void

/// Parses `source` and emits its classes and extensions, each followed by the test methods in its body.
@_cdecl("sweetpad_swift_declarations")
public func swiftDeclarations(
  source: UnsafePointer<UInt8>?,
  length: Int,
  context: UnsafeMutableRawPointer?,
  emit: EmitDeclaration
) {
  let tree = Parser.parse(source: UnsafeBufferPointer(start: source, count: length))
  let visitor = DeclarationVisitor { kind, name, superclass, offset in
    var name = name
    var superclass = superclass ?? ""
    name.withUTF8 { name in
      superclass.withUTF8 { superclass in
        emit(context, kind.rawValue, name.baseAddress, name.count, superclass.baseAddress, superclass.count, offset)
      }
    }
  }
  visitor.walk(tree)
}

private final class DeclarationVisitor: SyntaxVisitor {
  typealias Emit = (_ kind: DeclarationKind, _ name: String, _ superclass: String?, _ offset: Int) -> Void

  private let emit: Emit

  init(emit: @escaping Emit) {
    self.emit = emit
    super.init(viewMode: .sourceAccurate)
  }

  override func visit(_ node: ClassDeclSyntax) -> SyntaxVisitorContinueKind {
    emitEnclosingTypes(of: node)
    // Swift requires the superclass to come first. Anything after it is a protocol.
    let superclass = (node.inheritanceClause?.inheritedTypes.first?.type).flatMap(unqualifiedName)
    emit(.classDeclaration, node.name.identifierText, superclass, node.classKeyword.offset)
    emitTestMethods(in: node.memberBlock.members)
    return .visitChildren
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

extension TokenSyntax {
  fileprivate var offset: Int { positionAfterSkippingLeadingTrivia.utf8Offset }

  /// The name without the backticks that let it be a keyword.
  fileprivate var identifierText: String { identifier?.name ?? text }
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
