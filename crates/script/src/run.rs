//! Carries out one test.

use std::path::Path;

use firstbeep_core::ground::Ground;
use firstbeep_core::run::{TestLine, Verdict};
use starlark::environment::{Globals, GlobalsBuilder, LibraryExtension, Module};
use starlark::eval::Evaluator;
use starlark::syntax::{AstModule, Dialect};

use crate::bench::{Bench, Host};
use crate::catalog::{Script, list};
use crate::functions::functions;

/// Called after every test, also after one that failed or was stopped.
pub(crate) const AFTER: &str = "after";
/// Calls within calls. More would be a function that calls itself for ever.
const DEEPEST: usize = 50;
/// Bytes a script may use.
const LARGEST: usize = 64 * 1024 * 1024;

pub(crate) fn parse(file: &str, text: &str) -> starlark::Result<AstModule> {
    let dialect = Dialect { enable_f_strings: true, ..Dialect::Extended };
    AstModule::parse(file, text.to_string(), &dialect)
}

fn globals() -> Globals {
    let extensions = [LibraryExtension::StructType, LibraryExtension::Map, LibraryExtension::Filter];
    GlobalsBuilder::extended_by(&extensions).with(functions).build()
}

/// Finds a test of a script. The name of a file cannot lead out of the folder,
/// because only listed ones are found.
fn find(folder: &Path, file: &str, test: &str) -> Result<(Script, String), String> {
    let script = list(folder).into_iter().find(|script| script.file == file);
    let script = script.ok_or_else(|| format!("There is no script {file}"))?;
    if let Some(problem) = script.problem {
        return Err(problem);
    }
    let about = script.tests.iter().find(|t| t.name == test).map(|t| t.about.clone());
    let about = about.ok_or_else(|| format!("{file} has no test {test}"))?;
    Ok((script, about))
}

/// Runs a test of a script until it ends. An error means that it did not start.
pub fn run(folder: &Path, file: &str, test: &str, ground: Ground, host: Box<dyn Host>) -> Result<Verdict, String> {
    let (_, about) = find(folder, file, test)?;
    let text = std::fs::read_to_string(folder.join(file)).map_err(|e| format!("{file}: {e}"))?;
    let bench = Bench::install(ground, host);
    bench.tell(TestLine::Started { file: file.into(), name: test.into(), about, by: String::new() });
    let (verdict, note) = carry_out(&bench, file, &text, test);
    bench.tell(TestLine::Ended { verdict, note });
    Ok(verdict)
}

fn carry_out(bench: &Bench, file: &str, text: &str, test: &str) -> (Verdict, String) {
    let is_stopped = || bench.is_stopped();
    let result = Module::with_temp_heap(|module| {
        let ast = parse(file, text)?;
        let globals = globals();
        let mut eval = Evaluator::new(&module);
        eval.set_check_cancelled(Box::new(is_stopped));
        eval.set_max_callstack_size(DEEPEST)?;
        eval.set_max_heap_size(LARGEST)?;
        eval.eval_module(ast, &globals)?;
        let ended = call(&mut eval, &module, test).map(|()| None).unwrap_or_else(Some);
        let end = why(bench, ended);
        // Tidying up comes after the test in any case. If it goes wrong too, the
        // first reason is still the one that matters.
        if module.get(AFTER).is_some() && end.0 != Verdict::Interrupted {
            bench.begin_tidying();
            bench.tell(TestLine::Step { mark: None, line: 0, text: "Tidying up".into(), note: String::new() });
            let tidied = call(&mut eval, &module, AFTER).map(|()| None).unwrap_or_else(Some);
            let after = why(bench, tidied);
            if end.0 == Verdict::Passed && after.0 != Verdict::Passed {
                return Ok((after.0, format!("While tidying up: {}", after.1)));
            }
        }
        Ok(end)
    });
    result.unwrap_or_else(|mistake: starlark::Error| why(bench, Some(mistake)))
}

fn call<'v>(eval: &mut Evaluator<'v, '_, '_>, module: &Module<'v>, name: &str) -> starlark::Result<()> {
    let function = module.get(name).ok_or_else(|| starlark::Error::new_other(anyhow::anyhow!("no function {name}")))?;
    eval.eval_function(function, &[], &[]).map(|_| ())
}

/// The verdict, from the error that ended the script, if any.
fn why(bench: &Bench, error: Option<starlark::Error>) -> (Verdict, String) {
    match (bench.take_end(), error) {
        (Some(end), _) => end,
        (None, None) => (Verdict::Passed, String::new()),
        (None, Some(_)) if bench.is_stopped() => (Verdict::Stopped, "Stopped by a person".into()),
        (None, Some(mistake)) => (Verdict::Broken, explain(&mistake)),
    }
}

/// The mistake and its place, without the picture around it.
fn explain(mistake: &starlark::Error) -> String {
    let what = mistake.kind().to_string();
    match mistake.span() {
        Some(place) => format!("Line {}: {what}", place.resolve_span().begin.line + 1),
        None => what,
    }
}
