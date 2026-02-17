use std::path::PathBuf;

use anyhow::{anyhow, Context, Result};
use interpreter::{execute_main_with_repo, MapClassRepository};
use loader::ClassLoader;

fn main() {
    if let Err(err) = real_main() {
        eprintln!("rjvm: {err:#}");
        std::process::exit(1);
    }
}

fn real_main() -> Result<()> {
    let mut args = std::env::args().skip(1);
    let mut cp: Option<String> = None;
    let mut jar: Option<PathBuf> = None;
    let mut explicit_main: Option<String> = None;
    let mut positionals: Vec<String> = vec![];

    while let Some(arg) = args.next() {
        match arg.as_str() {
            "--help" | "-h" => {
                print_usage();
                return Ok(());
            }
            "--cp" => {
                cp = Some(
                    args.next()
                        .ok_or_else(|| anyhow!("--cp requires a value"))?,
                );
            }
            "--jar" => {
                jar = Some(PathBuf::from(
                    args.next()
                        .ok_or_else(|| anyhow!("--jar requires a value"))?,
                ));
            }
            "--main" => {
                explicit_main = Some(
                    args.next()
                        .ok_or_else(|| anyhow!("--main requires a value"))?
                        .replace('.', "/"),
                );
            }
            "--" => {
                positionals.extend(args);
                break;
            }
            _ => {
                positionals.push(arg);
            }
        }
    }

    let loader;
    let resolved_main;
    let app_args;

    if let Some(jar_path) = jar {
        let cp_text = cp.unwrap_or_else(|| jar_path.display().to_string());
        loader = ClassLoader::from_classpath(&cp_text)?;
        let manifest_main = ClassLoader::read_manifest_main_class(&jar_path)?;
        let has_explicit_main = explicit_main.is_some();
        let has_manifest_main = manifest_main.is_some();
        resolved_main = if let Some(cls) = explicit_main {
            cls
        } else if let Some(main) = manifest_main {
            main
        } else {
            let first = positionals
                .first()
                .ok_or_else(|| anyhow!("jar has no Main-Class; pass --main or <MainClass>"))?;
            first.replace('.', "/")
        };
        app_args = if has_explicit_main || has_manifest_main {
            positionals
        } else {
            positionals.into_iter().skip(1).collect()
        };
    } else {
        let cp_text = cp.unwrap_or_else(|| ".".to_string());
        loader = ClassLoader::from_classpath(&cp_text)?;
        let has_explicit_main = explicit_main.is_some();
        resolved_main = if let Some(main) = explicit_main {
            main
        } else {
            let first = positionals
                .first()
                .ok_or_else(|| anyhow!("missing <MainClass>"))?;
            first.replace('.', "/")
        };
        app_args = if has_explicit_main {
            positionals
        } else {
            positionals.into_iter().skip(1).collect()
        };
    }

    let classes = loader.load_all_classes().context("loading classpath")?;
    if !classes.contains_key(&resolved_main) {
        return Err(anyhow!("loading main class {resolved_main}: ClassNotFound"));
    }
    let repo = MapClassRepository::new(classes);
    let result = execute_main_with_repo(&resolved_main, &repo, &app_args)
        .context("executing main entrypoint")?;
    std::process::exit(result.exit_code);
}

fn print_usage() {
    eprintln!(
        "usage:\n  rjvm --cp <paths> [--main <MainClass>] <MainClass> [args...]\n  rjvm --jar <app.jar> [--main <MainClass>] [MainClass] [args...]"
    );
}
