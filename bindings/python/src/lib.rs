//! Python binding of the timmy_rule core, imported as `timmy_rule`.
//!
//! Conversion only: text goes in as code points (lone surrogates included,
//! so the core can refuse them like the prototype does), results come back
//! as dicts and tuples with the prototype's field names and values. Session
//! states are plain dicts that the caller passes back on the next turn.
//! `Rules` is the engine with other people's rules files laid over Tim's
//! (`Rules([text, ...])`); the module functions use Tim's rules alone.

use std::collections::BTreeMap;
use std::sync::OnceLock;

use pyo3::create_exception;
use pyo3::exceptions::{PyTypeError, PyValueError};
use pyo3::prelude::*;
use pyo3::types::{PyBytes, PyDict, PyList, PyString, PyTuple};

use timmy_core::{
    Action, ActionOutcome, Decision, Engine, MAX_LAYER, NameFact, NameProvenance, SessionError,
    SessionState, SessionVersion, TransitionResult,
};

create_exception!(timmy_rule, InvalidSessionMetadataError, PyValueError);
create_exception!(timmy_rule, InvalidSessionStateError, PyValueError);
create_exception!(timmy_rule, InvalidRulesError, PyValueError);

/// One engine per layer limit, 1..=MAX_LAYER.
fn per_layer(engine: &Engine) -> Vec<Engine> {
    (1..=MAX_LAYER)
        .map(|n| engine.clone().with_max_layer(n))
        .collect()
}

fn at_layer(engines: &[Engine], max_layer: u8) -> PyResult<&Engine> {
    usize::from(max_layer)
        .checked_sub(1)
        .and_then(|i| engines.get(i))
        .ok_or_else(|| PyValueError::new_err(format!("max_layer must be 1..={MAX_LAYER}")))
}

/// The built-in engine at each layer limit, built on first use.
fn engine(max_layer: u8) -> PyResult<&'static Engine> {
    static ENGINES: OnceLock<Vec<Engine>> = OnceLock::new();
    at_layer(
        ENGINES.get_or_init(|| per_layer(&Engine::builtin())),
        max_layer,
    )
}

/// Every code point of a Python `str`, lone surrogates included.
fn code_points(text: &Bound<'_, PyAny>) -> PyResult<Vec<u32>> {
    if !text.is_exact_instance_of::<PyString>() {
        return Err(PyTypeError::new_err("invalid_type: expected built-in str"));
    }
    let encoded = text.call_method1("encode", ("utf-32-le", "surrogatepass"))?;
    let bytes = encoded.cast::<PyBytes>()?.as_bytes();
    let (chunks, _) = bytes.as_chunks::<4>();
    Ok(chunks.iter().map(|&b| u32::from_le_bytes(b)).collect())
}

/// Text the core produced; every code point is a scalar value.
fn text_of(cps: &[u32]) -> String {
    cps.iter().filter_map(|&c| char::from_u32(c)).collect()
}

fn session_error(e: SessionError) -> PyErr {
    match e {
        SessionError::InvalidMetadata => InvalidSessionMetadataError::new_err(e.as_str()),
        SessionError::InvalidState => InvalidSessionStateError::new_err(e.as_str()),
        SessionError::InvalidInput(e) => PyValueError::new_err(e.to_string()),
    }
}

fn span<'py>(py: Python<'py>, (a, b): (usize, usize)) -> PyResult<Bound<'py, PyTuple>> {
    PyTuple::new(py, [a, b])
}

fn decision_dict<'py>(py: Python<'py>, d: &Decision) -> PyResult<Bound<'py, PyDict>> {
    let candidates = PyList::empty(py);
    for c in &d.candidates {
        let item = PyDict::new(py);
        item.set_item("rule_id", &c.rule_id)?;
        item.set_item("intent", c.intent.as_str())?;
        item.set_item("priority", c.priority)?;
        item.set_item("specificity", c.specificity)?;
        let spans = c
            .spans
            .iter()
            .map(|&s| span(py, s))
            .collect::<PyResult<Vec<_>>>()?;
        item.set_item("spans", PyTuple::new(py, spans)?)?;
        candidates.append(item)?;
    }
    let context = PyList::empty(py);
    for c in &d.context {
        let item = PyDict::new(py);
        item.set_item("source", c.source.as_str())?;
        item.set_item("context_span", span(py, c.context_span)?)?;
        let roles = PyList::empty(py);
        for r in &c.roles {
            let role = PyDict::new(py);
            role.set_item("role", r.role.as_str())?;
            role.set_item("rule_id", &r.rule_id)?;
            role.set_item("span", span(py, r.span)?)?;
            roles.append(role)?;
        }
        item.set_item("roles", roles)?;
        context.append(item)?;
    }
    let out = PyDict::new(py);
    out.set_item("kind", d.kind.as_str())?;
    out.set_item("matching_text", text_of(&d.matching_text))?;
    out.set_item("candidates", candidates)?;
    out.set_item("context", context)?;
    out.set_item("state", d.state.as_str())?;
    out.set_item("reason_code", d.reason.as_str())?;
    out.set_item("selection_basis", d.selection_basis.map(|b| b.as_str()))?;
    out.set_item("intent", d.intent().as_str())?;
    out.set_item("path", d.path().as_str())?;
    out.set_item("rule_id", d.rule_id())?;
    out.set_item("layer", d.layer)?;
    out.set_item("action", action_dict(py, d.action.as_ref())?)?;
    out.set_item("missing", d.missing.as_deref())?;
    match &d.courtesy {
        None => out.set_item("courtesy", py.None())?,
        Some(c) => {
            let courtesy = PyDict::new(py);
            courtesy.set_item("intent", c.intent.as_str())?;
            courtesy.set_item("first", c.first)?;
            out.set_item("courtesy", courtesy)?;
        }
    }
    Ok(out)
}

fn action_dict<'py>(py: Python<'py>, a: Option<&Action>) -> PyResult<Bound<'py, PyAny>> {
    let Some(a) = a else {
        return Ok(py.None().into_bound(py));
    };
    let out = PyDict::new(py);
    out.set_item("name", &a.name)?;
    let args = PyDict::new(py);
    for (k, v) in &a.args {
        args.set_item(k, v)?;
    }
    out.set_item("args", args)?;
    out.set_item("confirm", a.confirm)?;
    Ok(out.into_any())
}

fn version_dict<'py>(py: Python<'py>, v: &SessionVersion) -> PyResult<Bound<'py, PyDict>> {
    let out = PyDict::new(py);
    out.set_item("session_id", &v.session_id)?;
    out.set_item("generation", v.generation)?;
    out.set_item("revision", v.revision)?;
    Ok(out)
}

fn state_dict<'py>(py: Python<'py>, s: &SessionState) -> PyResult<Bound<'py, PyDict>> {
    let out = PyDict::new(py);
    out.set_item("version", version_dict(py, &s.version)?)?;
    match &s.name_fact {
        None => out.set_item("name_fact", py.None())?,
        Some(f) => {
            let p = PyDict::new(py);
            p.set_item("turn_id", &f.provenance.turn_id)?;
            p.set_item("span", span(py, f.provenance.span)?)?;
            p.set_item("rule_id", &f.provenance.rule_id)?;
            let fact = PyDict::new(py);
            fact.set_item("value", &f.value)?;
            fact.set_item("provenance", p)?;
            out.set_item("name_fact", fact)?;
        }
    }
    let counts = PyDict::new(py);
    for (k, v) in &s.reply_counts {
        counts.set_item(k, v)?;
    }
    out.set_item("reply_counts", counts)?;
    Ok(out)
}

fn field<'py>(d: &Bound<'py, PyAny>, key: &str) -> PyResult<Bound<'py, PyAny>> {
    d.get_item(key)
        .map_err(|_| InvalidSessionStateError::new_err("invalid_session_state"))
}

fn extract<'py, T>(v: &Bound<'py, PyAny>) -> PyResult<T>
where
    T: for<'a> FromPyObject<'a, 'py>,
{
    v.extract::<T>()
        .map_err(|_| InvalidSessionStateError::new_err("invalid_session_state"))
}

/// A state dict from Python; the core checks the contract.
fn state_from(s: &Bound<'_, PyAny>) -> PyResult<SessionState> {
    let v = field(s, "version")?;
    let version = SessionVersion {
        session_id: extract(&field(&v, "session_id")?)?,
        generation: extract(&field(&v, "generation")?)?,
        revision: extract(&field(&v, "revision")?)?,
    };
    let fact = field(s, "name_fact")?;
    let name_fact = if fact.is_none() {
        None
    } else {
        let p = field(&fact, "provenance")?;
        Some(NameFact {
            value: extract(&field(&fact, "value")?)?,
            provenance: NameProvenance {
                turn_id: extract(&field(&p, "turn_id")?)?,
                span: extract(&field(&p, "span")?)?,
                rule_id: extract(&field(&p, "rule_id")?)?,
            },
        })
    };
    let reply_counts: BTreeMap<String, u32> = extract(&field(s, "reply_counts")?)?;
    Ok(SessionState {
        version,
        name_fact,
        reply_counts,
    })
}

fn transition_dict<'py>(py: Python<'py>, t: &TransitionResult) -> PyResult<Bound<'py, PyDict>> {
    let r = &t.result;
    let e = &r.evidence;
    let evidence = PyDict::new(py);
    evidence.set_item("turn_id", &e.turn_id)?;
    evidence.set_item("interpretation", e.interpretation.as_str())?;
    evidence.set_item("owner", e.owner.as_str())?;
    evidence.set_item("rule_id", e.rule_id.as_deref())?;
    evidence.set_item("reason", e.reason.as_str())?;
    evidence.set_item("name_span", e.name_span.map(|s| span(py, s)).transpose()?)?;
    evidence.set_item("cue_span", e.cue_span.map(|s| span(py, s)).transpose()?)?;
    evidence.set_item("prior_fact_turn_id", e.prior_fact_turn_id.as_deref())?;
    evidence.set_item("outcome", e.outcome.as_str())?;
    let result = PyDict::new(py);
    result.set_item("status", r.status.as_str())?;
    result.set_item("response", &r.response)?;
    result.set_item("evidence", evidence)?;
    result.set_item(
        "delegated",
        r.delegated
            .as_ref()
            .map(|d| decision_dict(py, d))
            .transpose()?,
    )?;
    let out = PyDict::new(py);
    out.set_item("base", version_dict(py, &t.base)?)?;
    out.set_item("result", result)?;
    out.set_item("next_state", state_dict(py, &t.next_state)?)?;
    Ok(out)
}

/// The decision with all of its evidence.
#[pyfunction]
#[pyo3(signature = (text, *, max_layer = MAX_LAYER))]
fn decide<'py>(
    py: Python<'py>,
    text: &Bound<'py, PyAny>,
    max_layer: u8,
) -> PyResult<Bound<'py, PyDict>> {
    decide_with(py, engine(max_layer)?, text)
}

fn decide_with<'py>(
    py: Python<'py>,
    engine: &Engine,
    text: &Bound<'py, PyAny>,
) -> PyResult<Bound<'py, PyDict>> {
    let d = engine
        .decide(&code_points(text)?)
        .map_err(|e| PyValueError::new_err(e.to_string()))?;
    decision_dict(py, &d)
}

/// `{"intent", "response", "rule_id"}`, like the prototype's `Result`.
#[pyfunction]
#[pyo3(signature = (text, *, max_layer = MAX_LAYER))]
fn process_text<'py>(
    py: Python<'py>,
    text: &Bound<'py, PyAny>,
    max_layer: u8,
) -> PyResult<Bound<'py, PyDict>> {
    process_with(py, engine(max_layer)?, text)
}

fn process_with<'py>(
    py: Python<'py>,
    engine: &Engine,
    text: &Bound<'py, PyAny>,
) -> PyResult<Bound<'py, PyDict>> {
    let r = engine
        .process(&code_points(text)?)
        .map_err(|e| PyValueError::new_err(e.to_string()))?;
    let out = PyDict::new(py);
    out.set_item("intent", r.intent.as_str())?;
    out.set_item("response", r.response)?;
    out.set_item("rule_id", r.rule_id)?;
    out.set_item("action", action_dict(py, r.action.as_ref())?)?;
    Ok(out)
}

#[pyfunction]
#[pyo3(signature = (*, session_id))]
fn new_session<'py>(py: Python<'py>, session_id: &str) -> PyResult<Bound<'py, PyDict>> {
    state_dict(
        py,
        &timmy_core::new_session(session_id).map_err(session_error)?,
    )
}

#[pyfunction]
#[pyo3(signature = (text, state, *, session_id, turn_id, max_layer = MAX_LAYER))]
fn transition<'py>(
    py: Python<'py>,
    text: &Bound<'py, PyAny>,
    state: &Bound<'py, PyAny>,
    session_id: &str,
    turn_id: &str,
    max_layer: u8,
) -> PyResult<Bound<'py, PyDict>> {
    transition_with(py, engine(max_layer)?, text, state, session_id, turn_id)
}

fn transition_with<'py>(
    py: Python<'py>,
    engine: &Engine,
    text: &Bound<'py, PyAny>,
    state: &Bound<'py, PyAny>,
    session_id: &str,
    turn_id: &str,
) -> PyResult<Bound<'py, PyDict>> {
    let state = state_from(state)?;
    let t = timmy_core::transition(engine, &code_points(text)?, &state, session_id, turn_id)
        .map_err(session_error)?;
    transition_dict(py, &t)
}

/// Tim's rules with rules files of one's own laid over them, in order
/// (docs/SPEC.md, "ไฟล์เสริม"). The texts are the files' contents; reading
/// them is the caller's job.
#[pyclass(name = "Rules", frozen)]
struct Rules {
    engines: Vec<Engine>,
    intents: Vec<String>,
}

#[pymethods]
impl Rules {
    #[new]
    #[pyo3(signature = (overlays = Vec::new()))]
    fn new(overlays: Vec<String>) -> PyResult<Self> {
        let texts: Vec<&str> = overlays.iter().map(String::as_str).collect();
        let engine =
            Engine::builtin_with(&texts).map_err(|e| InvalidRulesError::new_err(e.to_string()))?;
        let intents = engine
            .declared_intents()
            .iter()
            .map(|i| i.as_str().to_owned())
            .collect();
        Ok(Rules {
            engines: per_layer(&engine),
            intents,
        })
    }

    /// The intents the rules files declared, Tim's small talk first.
    #[getter]
    fn intents(&self) -> Vec<String> {
        self.intents.clone()
    }

    #[pyo3(signature = (text, *, max_layer = MAX_LAYER))]
    fn decide<'py>(
        &self,
        py: Python<'py>,
        text: &Bound<'py, PyAny>,
        max_layer: u8,
    ) -> PyResult<Bound<'py, PyDict>> {
        decide_with(py, at_layer(&self.engines, max_layer)?, text)
    }

    #[pyo3(signature = (text, *, max_layer = MAX_LAYER))]
    fn process_text<'py>(
        &self,
        py: Python<'py>,
        text: &Bound<'py, PyAny>,
        max_layer: u8,
    ) -> PyResult<Bound<'py, PyDict>> {
        process_with(py, at_layer(&self.engines, max_layer)?, text)
    }

    /// Tim's reply after the program called `name` with `args`: `ok` and
    /// the function's result text. `None` for an undeclared function.
    #[pyo3(signature = (name, args, ok, result))]
    fn action_reply(
        &self,
        name: String,
        args: Vec<(String, String)>,
        ok: bool,
        result: String,
    ) -> PyResult<Option<String>> {
        let engine = at_layer(&self.engines, MAX_LAYER)?;
        let action = Action {
            name,
            args,
            confirm: false,
        };
        let outcome = if ok {
            ActionOutcome::Done(result)
        } else {
            ActionOutcome::Failed(result)
        };
        Ok(engine.action_reply(&action, &outcome))
    }

    #[pyo3(signature = (text, state, *, session_id, turn_id, max_layer = MAX_LAYER))]
    fn transition<'py>(
        &self,
        py: Python<'py>,
        text: &Bound<'py, PyAny>,
        state: &Bound<'py, PyAny>,
        session_id: &str,
        turn_id: &str,
        max_layer: u8,
    ) -> PyResult<Bound<'py, PyDict>> {
        let engine = at_layer(&self.engines, max_layer)?;
        transition_with(py, engine, text, state, session_id, turn_id)
    }
}

#[pyfunction]
#[pyo3(signature = (state, *, session_id))]
fn reset_session<'py>(
    py: Python<'py>,
    state: &Bound<'py, PyAny>,
    session_id: &str,
) -> PyResult<Bound<'py, PyDict>> {
    let state = state_from(state)?;
    state_dict(
        py,
        &timmy_core::reset_session(&state, session_id).map_err(session_error)?,
    )
}

#[pymodule(name = "timmy_rule")]
fn timmy_rule_module(m: &Bound<'_, PyModule>) -> PyResult<()> {
    m.add_function(wrap_pyfunction!(decide, m)?)?;
    m.add_function(wrap_pyfunction!(process_text, m)?)?;
    m.add_function(wrap_pyfunction!(new_session, m)?)?;
    m.add_function(wrap_pyfunction!(transition, m)?)?;
    m.add_function(wrap_pyfunction!(reset_session, m)?)?;
    m.add_class::<Rules>()?;
    let py = m.py();
    m.add(
        "InvalidSessionMetadataError",
        py.get_type::<InvalidSessionMetadataError>(),
    )?;
    m.add(
        "InvalidSessionStateError",
        py.get_type::<InvalidSessionStateError>(),
    )?;
    m.add("InvalidRulesError", py.get_type::<InvalidRulesError>())?;
    m.add("MAX_LAYER", MAX_LAYER)?;
    m.add("UNICODE_VERSION", timmy_core::UNICODE_VERSION)?;
    Ok(())
}
