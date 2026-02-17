//! Class loading from classpath directories and JAR files.

use std::collections::HashMap;
use std::fs::File;
use std::io::Read;
use std::path::{Path, PathBuf};

use anyhow::{anyhow, Context, Result};
use classfile::ClassFile;
use zip::ZipArchive;

#[derive(Debug, Clone)]
pub struct ClassLoader {
    entries: Vec<ClassPathEntry>,
}

#[derive(Debug, Clone)]
enum ClassPathEntry {
    Dir(PathBuf),
    Jar(PathBuf),
}

impl ClassLoader {
    pub fn from_classpath(cp: &str) -> Result<Self> {
        let mut entries = Vec::new();
        for raw in cp.split(':').filter(|s| !s.is_empty()) {
            let path = PathBuf::from(raw);
            if path.is_dir() {
                entries.push(ClassPathEntry::Dir(path));
            } else if path.is_file() && raw.ends_with(".jar") {
                entries.push(ClassPathEntry::Jar(path));
            }
        }

        if entries.is_empty() {
            return Err(anyhow!("empty or invalid classpath"));
        }

        Ok(Self { entries })
    }

    /// Bootstraps loader with mini-rt first, then user classpath.
    pub fn with_mini_rt(mini_rt_jar: &Path, user_cp: &str) -> Result<Self> {
        let mut entries = vec![ClassPathEntry::Jar(mini_rt_jar.to_path_buf())];
        let user = Self::from_classpath(user_cp)?;
        entries.extend(user.entries);
        Ok(Self { entries })
    }

    pub fn load_class(&self, binary_name: &str) -> Result<ClassFile> {
        let rel = format!("{binary_name}.class");
        for entry in &self.entries {
            if let Some(bytes) = read_entry(entry, &rel)? {
                return ClassFile::parse(&bytes)
                    .with_context(|| format!("failed parsing class {binary_name}"));
            }
        }
        Err(anyhow!("ClassNotFound: {binary_name}"))
    }

    /// Eagerly loads every class on the classpath, keeping first-definition wins.
    pub fn load_all_classes(&self) -> Result<HashMap<String, ClassFile>> {
        let mut out = HashMap::new();
        for entry in &self.entries {
            match entry {
                ClassPathEntry::Dir(dir) => {
                    let mut stack = vec![dir.clone()];
                    while let Some(path) = stack.pop() {
                        for item in std::fs::read_dir(&path)
                            .with_context(|| format!("read dir {}", path.display()))?
                        {
                            let item = item.with_context(|| {
                                format!("read dir entry under {}", path.display())
                            })?;
                            let item_path = item.path();
                            if item_path.is_dir() {
                                stack.push(item_path);
                                continue;
                            }
                            if item_path.extension().and_then(|e| e.to_str()) != Some("class") {
                                continue;
                            }
                            let rel = item_path
                                .strip_prefix(dir)
                                .with_context(|| {
                                    format!(
                                        "strip classpath prefix {} from {}",
                                        dir.display(),
                                        item_path.display()
                                    )
                                })?
                                .to_string_lossy()
                                .replace('\\', "/");
                            let Some(binary_name) = rel.strip_suffix(".class") else {
                                continue;
                            };
                            if out.contains_key(binary_name) {
                                continue;
                            }
                            let bytes = std::fs::read(&item_path)
                                .with_context(|| format!("read class {}", item_path.display()))?;
                            let class = ClassFile::parse(&bytes)
                                .with_context(|| format!("failed parsing class {binary_name}"))?;
                            out.insert(binary_name.to_string(), class);
                        }
                    }
                }
                ClassPathEntry::Jar(path) => {
                    let file =
                        File::open(path).with_context(|| format!("open jar {}", path.display()))?;
                    let mut archive = ZipArchive::new(file).context("open zip archive")?;
                    for i in 0..archive.len() {
                        let name = {
                            let item = archive.by_index(i).context("read zip entry header")?;
                            item.name().to_string()
                        };
                        if !name.ends_with(".class") {
                            continue;
                        }
                        let Some(binary_name) = name.strip_suffix(".class") else {
                            continue;
                        };
                        if out.contains_key(binary_name) {
                            continue;
                        }
                        let mut item = archive.by_name(&name).context("read class from jar")?;
                        let mut bytes = Vec::new();
                        item.read_to_end(&mut bytes)
                            .context("read class from jar")?;
                        let class = ClassFile::parse(&bytes)
                            .with_context(|| format!("failed parsing class {binary_name}"))?;
                        out.insert(binary_name.to_string(), class);
                    }
                }
            }
        }
        Ok(out)
    }

    pub fn read_manifest_main_class(jar: &Path) -> Result<Option<String>> {
        let file = File::open(jar).with_context(|| format!("open jar {}", jar.display()))?;
        let mut archive = ZipArchive::new(file).context("open zip archive")?;
        let Ok(mut mf) = archive.by_name("META-INF/MANIFEST.MF") else {
            return Ok(None);
        };
        let mut contents = String::new();
        mf.read_to_string(&mut contents).context("read manifest")?;

        for line in contents.lines() {
            if let Some(rest) = line.strip_prefix("Main-Class:") {
                return Ok(Some(rest.trim().replace('.', "/")));
            }
        }
        Ok(None)
    }
}

fn read_entry(entry: &ClassPathEntry, rel: &str) -> Result<Option<Vec<u8>>> {
    match entry {
        ClassPathEntry::Dir(dir) => {
            let path = dir.join(rel);
            if !path.exists() {
                return Ok(None);
            }
            let bytes =
                std::fs::read(&path).with_context(|| format!("read class {}", path.display()))?;
            Ok(Some(bytes))
        }
        ClassPathEntry::Jar(path) => {
            let file = File::open(path).with_context(|| format!("open jar {}", path.display()))?;
            let mut archive = ZipArchive::new(file).context("open zip archive")?;
            if let Ok(mut item) = archive.by_name(rel) {
                let mut bytes = Vec::new();
                item.read_to_end(&mut bytes)
                    .context("read class from jar")?;
                return Ok(Some(bytes));
            }
            Ok(None)
        }
    }
}

#[cfg(test)]
mod tests {
    use super::ClassLoader;
    use std::fs::File;
    use std::io::Write;
    use std::path::{Path, PathBuf};
    use std::time::{SystemTime, UNIX_EPOCH};
    use zip::write::FileOptions;

    fn unique_temp_dir(prefix: &str) -> PathBuf {
        let nanos = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .expect("clock")
            .as_nanos();
        let dir = std::env::temp_dir().join(format!(
            "rjvm-loader-{prefix}-{}-{nanos}",
            std::process::id()
        ));
        std::fs::create_dir_all(&dir).expect("create temp dir");
        dir
    }

    fn minimal_class_bytes(this_name: &str, super_name: &str) -> Vec<u8> {
        let mut data: Vec<u8> = vec![];
        data.extend_from_slice(&0xCAFEBABEu32.to_be_bytes());
        data.extend_from_slice(&0u16.to_be_bytes());
        data.extend_from_slice(&51u16.to_be_bytes());

        data.extend_from_slice(&5u16.to_be_bytes());

        data.push(7);
        data.extend_from_slice(&2u16.to_be_bytes());

        data.push(1);
        data.extend_from_slice(&(this_name.len() as u16).to_be_bytes());
        data.extend_from_slice(this_name.as_bytes());

        data.push(7);
        data.extend_from_slice(&4u16.to_be_bytes());

        data.push(1);
        data.extend_from_slice(&(super_name.len() as u16).to_be_bytes());
        data.extend_from_slice(super_name.as_bytes());

        data.extend_from_slice(&0x0021u16.to_be_bytes());
        data.extend_from_slice(&1u16.to_be_bytes());
        data.extend_from_slice(&3u16.to_be_bytes());
        data.extend_from_slice(&0u16.to_be_bytes());
        data.extend_from_slice(&0u16.to_be_bytes());
        data.extend_from_slice(&0u16.to_be_bytes());
        data.extend_from_slice(&0u16.to_be_bytes());
        data
    }

    fn write_class(root: &Path, binary_name: &str, bytes: &[u8]) {
        let path = root.join(format!("{binary_name}.class"));
        if let Some(parent) = path.parent() {
            std::fs::create_dir_all(parent).expect("create class parent");
        }
        std::fs::write(path, bytes).expect("write class");
    }

    fn write_jar(path: &Path, entries: &[(&str, Vec<u8>)], manifest: Option<&str>) {
        let file = File::create(path).expect("create jar");
        let mut zip = zip::ZipWriter::new(file);
        let opts = FileOptions::default();

        if let Some(mf) = manifest {
            zip.start_file("META-INF/MANIFEST.MF", opts)
                .expect("manifest header");
            zip.write_all(mf.as_bytes()).expect("manifest bytes");
        }

        for (name, bytes) in entries {
            zip.start_file(*name, opts).expect("entry header");
            zip.write_all(bytes).expect("entry bytes");
        }
        zip.finish().expect("finish jar");
    }

    #[test]
    fn rejects_empty_or_invalid_classpath() {
        let err = ClassLoader::from_classpath(":").expect_err("invalid cp");
        assert!(err.to_string().contains("empty or invalid classpath"));
    }

    #[test]
    fn loads_class_from_directory_entry() {
        let dir = unique_temp_dir("dir-load");
        write_class(
            &dir,
            "pkg/Main",
            &minimal_class_bytes("pkg/Main", "java/lang/Object"),
        );
        let loader = ClassLoader::from_classpath(dir.to_str().expect("utf8 path")).expect("loader");
        let class = loader.load_class("pkg/Main").expect("load class");
        assert_eq!(class.class_name().expect("class name"), "pkg/Main");
    }

    #[test]
    fn loads_class_from_jar_entry() {
        let dir = unique_temp_dir("jar-load");
        let jar = dir.join("app.jar");
        write_jar(
            &jar,
            &[(
                "pkg/Main.class",
                minimal_class_bytes("pkg/Main", "java/lang/Object"),
            )],
            None,
        );
        let loader = ClassLoader::from_classpath(jar.to_str().expect("utf8 path")).expect("loader");
        let class = loader.load_class("pkg/Main").expect("load class");
        assert_eq!(class.class_name().expect("class name"), "pkg/Main");
    }

    #[test]
    fn classpath_order_prefers_first_definition() {
        let first = unique_temp_dir("first");
        let second = unique_temp_dir("second");
        write_class(
            &first,
            "pkg/Main",
            &minimal_class_bytes("pkg/Main", "first/Super"),
        );
        write_class(
            &second,
            "pkg/Main",
            &minimal_class_bytes("pkg/Main", "second/Super"),
        );
        let cp = format!(
            "{}:{}",
            first.to_str().expect("utf8 path"),
            second.to_str().expect("utf8 path")
        );
        let loader = ClassLoader::from_classpath(&cp).expect("loader");
        let class = loader.load_class("pkg/Main").expect("load class");
        let super_name = class
            .constant_pool
            .class_name(class.super_class)
            .expect("super class");
        assert_eq!(super_name, "first/Super");
    }

    #[test]
    fn load_all_classes_keeps_first_definition() {
        let first = unique_temp_dir("all-first");
        let second = unique_temp_dir("all-second");
        write_class(
            &first,
            "pkg/Main",
            &minimal_class_bytes("pkg/Main", "first/Super"),
        );
        write_class(
            &second,
            "pkg/Main",
            &minimal_class_bytes("pkg/Main", "second/Super"),
        );
        write_class(
            &second,
            "pkg/Other",
            &minimal_class_bytes("pkg/Other", "java/lang/Object"),
        );

        let cp = format!(
            "{}:{}",
            first.to_str().expect("utf8 path"),
            second.to_str().expect("utf8 path")
        );
        let loader = ClassLoader::from_classpath(&cp).expect("loader");
        let all = loader.load_all_classes().expect("load all");
        let class = all.get("pkg/Main").expect("main class");
        let super_name = class
            .constant_pool
            .class_name(class.super_class)
            .expect("super class");
        assert_eq!(super_name, "first/Super");
        assert!(all.contains_key("pkg/Other"));
    }

    #[test]
    fn reads_manifest_main_class_and_normalizes_dots() {
        let dir = unique_temp_dir("manifest");
        let jar = dir.join("app.jar");
        write_jar(
            &jar,
            &[],
            Some("Manifest-Version: 1.0\nMain-Class: com.example.Main\n"),
        );
        let main = ClassLoader::read_manifest_main_class(&jar).expect("manifest parse");
        assert_eq!(main.as_deref(), Some("com/example/Main"));
    }

    #[test]
    fn missing_manifest_yields_none() {
        let dir = unique_temp_dir("manifest-missing");
        let jar = dir.join("app.jar");
        write_jar(&jar, &[], None);
        let main = ClassLoader::read_manifest_main_class(&jar).expect("manifest parse");
        assert!(main.is_none());
    }
}
