//! Swift source parsing, through Apple's `SwiftSyntax`. The Swift side is the package in `../swift`, which
//! `build.rs` links in when the `swift-source` feature is on and the target is macOS.

/// A class or an extension, with the XCTest methods in its body.
pub struct TypeDeclaration {
    pub name: String,
    /// The first type a class inherits from, which is a protocol when it has no superclass.
    pub superclass: Option<String>,
    pub is_extension: bool,
    /// The types a class is nested in, outermost first.
    pub enclosing_types: Vec<EnclosingType>,
    /// UTF-8 offset of the `class` or `extension` keyword.
    pub offset: usize,
    pub test_methods: Vec<TestMethod>,
}

/// What Swift Testing can run.
pub struct Suite {
    /// The type's name, after those of the types it is nested in, outermost first.
    pub path: Vec<String>,
    /// The name its `@Suite` attribute gives it.
    pub display_name: Option<String>,
    /// UTF-8 offset of the keyword that declares it.
    pub offset: usize,
}

pub struct TestFunction {
    /// The types it is in, outermost first.
    pub suite: Vec<String>,
    /// With the argument labels, as in `adds(_:to:)`.
    pub name: String,
    /// The name its `@Test` attribute gives it.
    pub display_name: Option<String>,
    /// UTF-8 offset of the `func` keyword.
    pub offset: usize,
}

/// What a file declares, in source order.
#[derive(Default)]
pub struct Declarations {
    /// Classes and extensions.
    pub types: Vec<TypeDeclaration>,
    /// Every type that can hold Swift Testing tests, whether or not it does.
    pub suites: Vec<Suite>,
    /// The functions with the `@Test` attribute.
    pub test_functions: Vec<TestFunction>,
}

pub struct EnclosingType {
    /// `class`, `struct` or `enum`.
    pub kind: &'static str,
    pub name: String,
}

pub struct TestMethod {
    pub name: String,
    /// UTF-8 offset of the `func` keyword.
    pub offset: usize,
}

/// What `source` declares.
#[cfg(swift_source)]
#[expect(
    clippy::unnecessary_wraps,
    reason = "a build without the Swift parser returns an error"
)]
pub fn declarations(source: &str) -> Result<Declarations, &'static str> {
    use std::ffi::c_void;

    #[derive(Default)]
    struct Collected {
        declarations: Declarations,
        /// What is around the next class.
        enclosing_types: Vec<EnclosingType>,
        /// What is around the next suite or test function.
        suite: Vec<String>,
    }

    type Emit = unsafe extern "C" fn(
        context: *mut c_void,
        kind: u8,
        name: *const u8,
        name_length: isize,
        detail: *const u8,
        detail_length: isize,
        offset: isize,
    );

    unsafe extern "C" {
        fn sweetpad_swift_declarations(
            source: *const u8,
            length: isize,
            context: *mut c_void,
            emit: Emit,
        );
    }

    /// # Safety
    /// `start` is null or points at `length` readable bytes.
    unsafe fn text(start: *const u8, length: isize) -> String {
        if start.is_null() {
            return String::new();
        }
        // SAFETY: the caller's contract.
        let bytes = unsafe { std::slice::from_raw_parts(start, length.unsigned_abs()) };
        String::from_utf8_lossy(bytes).into_owned()
    }

    unsafe extern "C" fn collect(
        context: *mut c_void,
        kind: u8,
        name: *const u8,
        name_length: isize,
        detail: *const u8,
        detail_length: isize,
        offset: isize,
    ) {
        // SAFETY: `context` is the value passed below, which nothing else touches during the call, and
        // the strings are valid for as long as this runs.
        let (collected, name, detail) = unsafe {
            (
                &mut *context.cast::<Collected>(),
                text(name, name_length),
                text(detail, detail_length),
            )
        };
        let offset = offset.unsigned_abs();
        let detail = (!detail.is_empty()).then_some(detail);
        let mut enclosing = |kind, name| {
            collected.enclosing_types.push(EnclosingType { kind, name });
        };
        // `DeclarationKind` in SwiftSource.swift.
        match kind {
            2 => {
                if let Some(declaration) = collected.declarations.types.last_mut() {
                    declaration.test_methods.push(TestMethod { name, offset });
                }
            }
            3 => enclosing("class", name),
            4 => enclosing("struct", name),
            5 => enclosing("enum", name),
            6 => collected.suite.push(name),
            7 => {
                let mut path = std::mem::take(&mut collected.suite);
                path.push(name);
                collected.declarations.suites.push(Suite {
                    path,
                    display_name: detail,
                    offset,
                });
            }
            8 => collected.declarations.test_functions.push(TestFunction {
                suite: std::mem::take(&mut collected.suite),
                name,
                display_name: detail,
                offset,
            }),
            _ => collected.declarations.types.push(TypeDeclaration {
                name,
                superclass: detail,
                is_extension: kind == 1,
                enclosing_types: std::mem::take(&mut collected.enclosing_types),
                offset,
                test_methods: Vec::new(),
            }),
        }
    }

    let mut collected = Collected::default();
    // SAFETY: the signature matches the Swift function's, `source` outlives the call, and the callback
    // only runs during it.
    unsafe {
        sweetpad_swift_declarations(
            source.as_ptr(),
            source.len().cast_signed(),
            (&raw mut collected).cast(),
            collect,
        );
    }
    Ok(collected.declarations)
}

#[cfg(not(swift_source))]
pub fn declarations(_source: &str) -> Result<Declarations, &'static str> {
    Err("this build of the addon has no Swift parser")
}

/// Converts ascending UTF-8 offsets into `text` to editor positions.
pub struct Positions<'a> {
    text: &'a str,
    offset: usize,
    line: u32,
    character: u32,
}

impl<'a> Positions<'a> {
    pub fn new(text: &'a str) -> Self {
        Self {
            text,
            offset: 0,
            line: 0,
            character: 0,
        }
    }

    /// The zero-based line and UTF-16 column at `offset`. Lines end where the editor ends them: at a line
    /// feed, a carriage return, or both.
    pub fn at(&mut self, offset: usize) -> (u32, u32) {
        if offset < self.offset {
            *self = Self::new(self.text);
        }
        let mut skipped = self
            .text
            .get(self.offset..offset)
            .unwrap_or_default()
            .chars()
            .peekable();
        while let Some(c) = skipped.next() {
            if c == '\n' || (c == '\r' && skipped.peek() != Some(&'\n')) {
                self.line += 1;
                self.character = 0;
            } else {
                self.character += u32::from(c > '\u{FFFF}') + 1;
            }
        }
        self.offset = offset;
        (self.line, self.character)
    }
}

#[cfg(test)]
mod tests {
    use super::Positions;

    #[test]
    fn positions_count_utf16_units_and_every_line_ending() {
        let text = "aé😀b\nc\r\nd\re";
        let mut positions = Positions::new(text);
        let mut at = |c: char| positions.at(text.find(c).unwrap());
        assert_eq!(at('a'), (0, 0));
        assert_eq!(at('😀'), (0, 2));
        assert_eq!(at('b'), (0, 4));
        assert_eq!(at('c'), (1, 0));
        assert_eq!(at('d'), (2, 0));
        assert_eq!(at('e'), (3, 0));
        assert_eq!(at('é'), (0, 1));
    }
}
