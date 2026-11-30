//! A class-file reader for the cite lane: what bytecode each member of a Mojang class holds.
//!
//! This machine has no JDK, so `javap` does not exist here. This program reads a `.class` file
//! (JVMS 4.1) — the constant pool, the fields, the methods and each method's `Code` attribute — and
//! prints every member as the inclusive range the law's own comments use: `ItemEntity.tick 0-558`
//! means the body is 559 bytes, byte 0 through byte 558.
//!
//! A **field** has no bytecode, so it has no range; what is checkable about one is whether it exists
//! and, when it carries a `ConstantValue`, what that value is. Printing a range for a field would be
//! inventing one, so this refuses to.
//!
//!   classdump <file.class> [member...]     one class, every member or those whose name starts with
//!   classdump --pool <file.class>          where the reader thinks the constant pool ends
//!   classdump --tokens <jar-root>          `Class.member` lines from stdin, resolved against an
//!                                          extracted jar tree (the class, then its superclasses)
//!
//! A token prints, after a tab: `0-N` (a method), `field <descriptor> = <constant>` or
//! `field <descriptor> no-constant`, or why it could not be resolved.

use std::collections::BTreeMap;
use std::io::Read;
use std::path::{Path, PathBuf};

struct Reader<'a> {
    bytes: &'a [u8],
    at: usize,
}

impl<'a> Reader<'a> {
    fn u1(&mut self) -> u8 {
        let b = self.bytes[self.at];
        self.at += 1;
        b
    }
    fn u2(&mut self) -> u16 {
        let v = u16::from_be_bytes([self.bytes[self.at], self.bytes[self.at + 1]]);
        self.at += 2;
        v
    }
    fn u4(&mut self) -> u32 {
        let b = &self.bytes[self.at..self.at + 4];
        self.at += 4;
        u32::from_be_bytes([b[0], b[1], b[2], b[3]])
    }
    fn skip(&mut self, n: usize) {
        self.at += n;
    }
    fn take(&mut self, n: usize) -> &'a [u8] {
        let s = &self.bytes[self.at..self.at + n];
        self.at += n;
        s
    }
}

#[derive(Clone)]
enum Cp {
    Utf8(String),
    Int(i32),
    Float(f32),
    Long(i64),
    Double(f64),
    Str(u16),
    Class(u16),
    Other,
    Hole, // the second slot of a Long or a Double
}

struct Method {
    name: String,
    descriptor: String,
    code: Option<u32>,
}

struct Field {
    name: String,
    descriptor: String,
    constant: Option<String>,
}

struct Class {
    name: String,
    super_name: String,
    methods: Vec<Method>,
    fields: Vec<Field>,
}

fn short(name: &str) -> &str {
    name.rsplit('/').next().unwrap_or(name)
}

fn read_class(bytes: &[u8]) -> Result<Class, String> {
    let mut r = Reader { bytes, at: 0 };
    if r.u4() != 0xCAFE_BABE {
        return Err("not a class file: no CAFEBABE".into());
    }
    let _minor = r.u2();
    let _major = r.u2();
    let count = r.u2() as usize;
    let mut pool: Vec<Cp> = Vec::with_capacity(count);
    pool.push(Cp::Other); // the pool is one-based
    let mut index = 1;
    while index < count {
        let tag = r.u1();
        let entry = match tag {
            1 => {
                let len = r.u2() as usize;
                Cp::Utf8(String::from_utf8_lossy(r.take(len)).into_owned())
            }
            3 => Cp::Int(r.u4() as i32),
            4 => Cp::Float(f32::from_bits(r.u4())),
            5 => {
                let hi = r.u4() as u64;
                let lo = r.u4() as u64;
                Cp::Long(((hi << 32) | lo) as i64)
            }
            6 => {
                let hi = r.u4() as u64;
                let lo = r.u4() as u64;
                Cp::Double(f64::from_bits((hi << 32) | lo))
            }
            7 => Cp::Class(r.u2()),
            8 => Cp::Str(r.u2()),
            9 | 10 | 11 | 12 | 17 | 18 => {
                r.skip(4);
                Cp::Other
            }
            15 => {
                r.skip(3);
                Cp::Other
            }
            16 | 19 | 20 => {
                r.skip(2);
                Cp::Other
            }
            other => return Err(format!("constant pool tag {other} at index {index}")),
        };
        let wide = matches!(entry, Cp::Long(_) | Cp::Double(_));
        pool.push(entry);
        if wide {
            // A Long or a Double holds two slots and the index after it is unusable: the vector is
            // indexed by pool index, so the second slot is a hole and not a shift.
            pool.push(Cp::Hole);
        }
        index += if wide { 2 } else { 1 };
    }
    let class_name = |i: u16| -> String {
        match pool.get(i as usize) {
            Some(Cp::Class(target)) => match pool.get(*target as usize) {
                Some(Cp::Utf8(name)) => name.clone(),
                _ => String::from("<class name is not utf8>"),
            },
            _ => String::from("<no such class entry>"),
        }
    };
    let _access = r.u2();
    let this_class = r.u2();
    let super_class = r.u2();
    let name = class_name(this_class);
    let super_name = if super_class == 0 { String::new() } else { class_name(super_class) };
    let ifaces = r.u2();
    r.skip(2 * ifaces as usize);
    fn read_attributes<'a>(r: &mut Reader<'a>, pool: &Vec<Cp>) -> Vec<(String, usize, usize)> {
        let mut out = Vec::new();
        let attrs = r.u2();
        for _ in 0..attrs {
            let name_index = r.u2();
            let len = r.u4() as usize;
            let start = r.at;
            let label = match pool.get(name_index as usize) {
                Some(Cp::Utf8(s)) => s.clone(),
                _ => String::from("<not a utf8 entry>"),
            };
            out.push((label, start, len));
            r.skip(len);
        }
        out
    }
    let fields_count = r.u2();
    let mut fields = Vec::new();
    for _ in 0..fields_count {
        let _acc = r.u2();
        let name_index = r.u2();
        let descriptor_index = r.u2();
        let attrs = read_attributes(&mut r, &pool);
        let mut constant = None;
        for (label, start, len) in attrs {
            if label == "ConstantValue" && len == 2 {
                let at = u16::from_be_bytes([bytes[start], bytes[start + 1]]) as usize;
                constant = Some(match pool.get(at) {
                    Some(Cp::Int(v)) => format!("{v}"),
                    Some(Cp::Float(v)) => format!("{v}f"),
                    Some(Cp::Long(v)) => format!("{v}L"),
                    Some(Cp::Double(v)) => format!("{v}"),
                    Some(Cp::Str(s)) => match pool.get(*s as usize) {
                        Some(Cp::Utf8(text)) => format!("{text:?}"),
                        _ => String::from("<string>"),
                    },
                    _ => String::from("<not a constant>"),
                });
            }
        }
        fields.push(Field {
            name: match pool.get(name_index as usize) {
                Some(Cp::Utf8(s)) => s.clone(),
                _ => String::from("<not a utf8 entry>"),
            },
            descriptor: match pool.get(descriptor_index as usize) {
                Some(Cp::Utf8(s)) => s.clone(),
                _ => String::from("<not a utf8 entry>"),
            },
            constant,
        });
    }
    let methods_count = r.u2();
    let mut methods = Vec::new();
    for _ in 0..methods_count {
        let _acc = r.u2();
        let name_index = r.u2();
        let descriptor_index = r.u2();
        let attrs = read_attributes(&mut r, &pool);
        let mut code = None;
        for (label, start, len) in attrs {
            if label == "Code" {
                let mut rr = Reader { bytes, at: start };
                let _max_stack = rr.u2();
                let _max_locals = rr.u2();
                let n = rr.u4();
                if n as usize + 8 > len {
                    return Err(format!("Code attribute of {len} bytes claims {n} bytes of code"));
                }
                code = Some(n);
            }
        }
        methods.push(Method {
            name: match pool.get(name_index as usize) {
                Some(Cp::Utf8(s)) => s.clone(),
                _ => String::from("<not a utf8 entry>"),
            },
            descriptor: match pool.get(descriptor_index as usize) {
                Some(Cp::Utf8(s)) => s.clone(),
                _ => String::from("<not a utf8 entry>"),
            },
            code,
        });
    }
    Ok(Class { name, super_name, methods, fields })
}

/// One class file, by path: what the reader found in it.
fn read_file(path: &Path) -> Result<Class, String> {
    let bytes = std::fs::read(path).map_err(|e| format!("{}: {e}", path.display()))?;
    read_class(&bytes)
}

fn describe(class: &Class, member: &str) -> Option<String> {
    let mut found = Vec::new();
    for method in class.methods.iter().filter(|m| m.name == member) {
        found.push(match method.code {
            Some(len) => format!("0-{} desc={}", len - 1, method.descriptor),
            None => format!("no-code desc={}", method.descriptor),
        });
    }
    for field in class.fields.iter().filter(|f| f.name == member) {
        found.push(match &field.constant {
            Some(value) => format!("field {} = {value}", field.descriptor),
            None => format!("field {} no-constant", field.descriptor),
        });
    }
    if found.is_empty() {
        None
    } else if found.len() == 1 {
        Some(found.remove(0))
    } else {
        Some(format!("OVERLOADED {} {}", found.len(), found.join(" ")))
    }
}

/// Class files of an extracted jar, by simple name.
fn tree(root: &Path) -> BTreeMap<String, Vec<PathBuf>> {
    let mut out: BTreeMap<String, Vec<PathBuf>> = BTreeMap::new();
    let mut stack = vec![root.to_path_buf()];
    while let Some(dir) = stack.pop() {
        let Ok(entries) = std::fs::read_dir(&dir) else { continue };
        for entry in entries.flatten() {
            let path = entry.path();
            if path.is_dir() {
                stack.push(path);
            } else if path.extension().and_then(|e| e.to_str()) == Some("class") {
                let stem = path.file_stem().unwrap_or_default().to_string_lossy().to_string();
                out.entry(stem).or_default().push(path);
            }
        }
    }
    out
}

fn resolved(
    classes: &BTreeMap<String, Vec<PathBuf>>,
    class: &str,
    member: &str,
) -> String {
    let Some(paths) = classes.get(class) else {
        return format!("UNRESOLVED no class file named {class}.class");
    };
    if paths.len() > 1 {
        return format!("AMBIGUOUS {} candidates for {class}", paths.len());
    }
    let mut current = match read_file(&paths[0]) {
        Ok(c) => c,
        Err(why) => return format!("MALFORMED {why}"),
    };
    let mut walked = Vec::new();
    loop {
        if let Some(found) = describe(&current, member) {
            let where_ = short(&current.name);
            return if walked.is_empty() { found } else { format!("{found} (inherited from {where_})") };
        }
        walked.push(short(&current.name).to_string());
        let super_name = current.super_name.clone();
        if super_name.is_empty() || super_name.starts_with("java/") {
            // `java/lang/Object` is the end of the line, and the jars ship no `java/` classes: that
            // is not a missing member, it is the top of the walk.
            break;
        }
        match classes.get(short(&super_name)) {
            Some(paths) if paths.len() == 1 => match read_file(&paths[0]) {
                Ok(next) => current = next,
                Err(why) => return format!("MALFORMED in {super_name}: {why}"),
            },
            Some(_) => return format!("AMBIGUOUS superclass {super_name}"),
            None => return format!("NO-SUCH-MEMBER (no superclass file for {super_name})"),
        }
    }
    format!("NO-SUCH-MEMBER (walked {})", walked.join(" < "))
}

fn tokens(root: &Path) {
    let classes = tree(root);
    let mut text = String::new();
    std::io::stdin().read_to_string(&mut text).expect("stdin");
    for token in text.split_whitespace() {
        let (class, member) = match token.split_once('.') {
            Some(pair) => pair,
            None => {
                println!("{token}\tNOT-A-MEMBER");
                continue;
            }
        };
        println!("{token}\t{}", resolved(&classes, class, member));
    }
}

/// Parse every class of an extracted jar: a walk that is off anywhere shows up as a member count that
/// disagrees with the class files it read, or as a `Code` attribute that cannot hold its own code.
fn audit(root: &Path) {
    let classes = tree(root);
    let (mut files, mut methods, mut fields, mut bytes) = (0usize, 0usize, 0usize, 0usize);
    for (_, paths) in &classes {
        for path in paths {
            let data = std::fs::read(path).expect("a class file");
            bytes += data.len();
            match read_class(&data) {
                Ok(class) => {
                    files += 1;
                    methods += class.methods.len();
                    fields += class.fields.len();
                }
                Err(why) => {
                    println!("FAILED {}: {why}", path.display());
                    std::process::exit(1);
                }
            }
        }
    }
    println!("{files} classes, {bytes} bytes, {methods} methods, {fields} fields: every Code attribute holds its own code");
}

fn pool_of(bytes: &[u8]) {
    let mut r = Reader { bytes, at: 8 };
    let count = r.u2();
    println!("pool constant_pool_count = {count}");
    let mut index = 1u32;
    while index < count as u32 {
        let tag = r.u1();
        let start = r.at;
        match tag {
            1 => {
                let len = r.u2() as usize;
                let s = String::from_utf8_lossy(r.take(len)).into_owned();
                println!("{index}: tag 1 utf8 len={len} {}", &s[..s.len().min(40)]);
            }
            3 | 4 => {
                r.skip(4);
                println!("{index}: tag {tag}");
            }
            5 | 6 => {
                r.skip(8);
                println!("{index}: tag {tag} wide");
                index += 1;
            }
            7 => println!("{index}: tag 7 class -> {}", r.u2()),
            8 => println!("{index}: tag 8 string -> {}", r.u2()),
            9 | 10 | 11 | 12 | 17 | 18 => {
                r.skip(4);
                println!("{index}: tag {tag}");
            }
            15 => {
                r.skip(3);
                println!("{index}: tag 15");
            }
            16 | 19 | 20 => {
                r.skip(2);
                println!("{index}: tag {tag}");
            }
            other => {
                println!("{index}: UNKNOWN TAG {other} at byte {start}");
                break;
            }
        }
        index += 1;
    }
    println!("pool ended at index {index} of {count}, byte {}", r.at);
    let end = (r.at + 10).min(bytes.len());
    println!("next bytes: {:02x?}", &bytes[r.at..end]);
}

fn main() {
    let args: Vec<String> = std::env::args().skip(1).collect();
    if args.first().map(String::as_str) == Some("--audit") {
        audit(&PathBuf::from(args.get(1).expect("a jar root")));
        return;
    }
    if args.first().map(String::as_str) == Some("--pool") {
        let path = PathBuf::from(args.get(1).expect("a class file"));
        let bytes = std::fs::read(&path).expect("a class file");
        pool_of(&bytes);
        return;
    }
    if args.first().map(String::as_str) == Some("--tokens") {
        let root = args.get(1).map(PathBuf::from).unwrap_or_else(|| PathBuf::from("."));
        tokens(&root);
        return;
    }
    if args.is_empty() {
        eprintln!("usage: classdump <file.class> [member...] | --tokens <jar-root> | --pool <file>");
        std::process::exit(2);
    }
    let path = PathBuf::from(&args[0]);
    let class = match read_file(&path) {
        Ok(c) => c,
        Err(why) => {
            eprintln!("{why}");
            std::process::exit(1);
        }
    };
    let only = &args[1..];
    let mut shown = 0;
    for method in &class.methods {
        if !only.is_empty() && !only.iter().any(|want| method.name.starts_with(want.as_str())) {
            continue;
        }
        match method.code {
            Some(len) => println!("{}.{} 0-{} desc={}", short(&class.name), method.name, len - 1, method.descriptor),
            None => println!("{}.{} no-code desc={}", short(&class.name), method.name, method.descriptor),
        }
        shown += 1;
    }
    for field in &class.fields {
        if !only.is_empty() && !only.iter().any(|want| field.name.starts_with(want.as_str())) {
            continue;
        }
        match &field.constant {
            Some(value) => println!("{}.{} field {} = {value}", short(&class.name), field.name, field.descriptor),
            None => println!("{}.{} field {} no-constant", short(&class.name), field.name, field.descriptor),
        }
        shown += 1;
    }
    if shown == 0 {
        eprintln!("{}: no member matched", path.display());
        std::process::exit(1);
    }
}
