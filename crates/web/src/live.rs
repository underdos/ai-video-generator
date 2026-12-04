//! Live Production updates in the browser (US 91). The server sends the ids
//! of changed Productions as Server-Sent Events (fed by Postgres
//! `LISTEN/NOTIFY`); pages reload their data when one they show changed.

/// Where the server streams Production changes.
pub const LIVE_PATH: &str = "/api/produksi/live";

/// The Server-Sent Event name; its data is the changed Production ids,
/// comma separated.
pub const EVENT: &str = "production";

/// What changed.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Change {
    /// These Productions changed.
    Productions(Vec<i64>),
    /// The stream reconnected, so anything may have changed meanwhile.
    Anything,
}

impl Change {
    /// Whether the Production `id` may have changed.
    pub fn touches(&self, id: i64) -> bool {
        match self {
            Change::Productions(ids) => ids.contains(&id),
            Change::Anything => true,
        }
    }
}

/// Reads an event's data: ids separated by commas.
pub fn parse(data: &str) -> Change {
    Change::Productions(
        data.split(',')
            .filter_map(|id| id.trim().parse().ok())
            .collect(),
    )
}

/// Calls `on_change` for every Production change while the calling
/// component lives. Only in the browser; server rendering ignores it.
pub fn on_production_change(on_change: impl Fn(Change) + 'static) {
    #[cfg(feature = "hydrate")]
    {
        use std::cell::Cell;

        use leptos::prelude::on_cleanup;
        use std::rc::Rc;

        use wasm_bindgen::JsCast;
        use wasm_bindgen::closure::Closure;

        let Ok(source) = web_sys::EventSource::new(LIVE_PATH) else {
            return;
        };
        let on_change = Rc::new(on_change);
        let notify = on_change.clone();
        let on_event =
            Closure::<dyn Fn(web_sys::MessageEvent)>::new(move |event: web_sys::MessageEvent| {
                notify(parse(&event.data().as_string().unwrap_or_default()));
            });
        // The browser reconnects by itself; after a reconnect (not the
        // first connection) changes may have been missed.
        let opened = Cell::new(false);
        let on_open = Closure::<dyn Fn()>::new(move || {
            if opened.replace(true) {
                on_change(Change::Anything);
            }
        });
        let _ = source.add_event_listener_with_callback(EVENT, on_event.as_ref().unchecked_ref());
        let _ = source.add_event_listener_with_callback("open", on_open.as_ref().unchecked_ref());
        let held = send_wrapper::SendWrapper::new((source, on_event, on_open));
        on_cleanup(move || {
            let (source, _on_event, _on_open) = held.take();
            source.close();
        });
    }
    #[cfg(not(feature = "hydrate"))]
    let _ = on_change;
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn event_data_names_the_changed_productions() {
        assert_eq!(parse("3,12"), Change::Productions(vec![3, 12]));
        assert!(parse("3,12").touches(12));
        assert!(!parse("3").touches(12));
        assert!(Change::Anything.touches(12));
    }
}
