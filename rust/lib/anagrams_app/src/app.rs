//! The search page: a form, a status line, and matches as they arrive.

use crate::form::FormState;
use crate::messages;
use crate::search::{Search, SearchStatus};
use leptos::html::Input;
use leptos::prelude::*;
use leptos_meta::{MetaTags, Title, provide_meta_context};
use leptos_router::NavigateOptions;
use leptos_router::components::{Route, Router, Routes};
use leptos_router::hooks::{use_location, use_navigate};
use leptos_router::path;

/// Renders the document around [`App`].
///
/// `options` tells the hydration script where to load the WebAssembly bundle.
pub fn shell(options: LeptosOptions) -> impl IntoView {
    let options = options.clone();
    view! {
        <!DOCTYPE html>
        <html lang="ru">
            <head>
                <meta charset="utf-8"/>
                <meta name="viewport" content="width=device-width, initial-scale=1"/>
                <style>{stylesheet()}</style>
                <HydrationScripts options/>
                <MetaTags/>
            </head>
            <body>
                <App/>
            </body>
        </html>
    }
}

/// The application: the search page, and a fallback for any other path.
#[component]
pub fn App() -> impl IntoView {
    provide_meta_context();
    view! {
        <Router>
            <Routes fallback=|| view! { <p class="status">"Страница не найдена"</p> }>
                <Route path=path!("/") view=SearchPage/>
            </Routes>
        </Router>
    }
}

#[derive(Copy, Clone)]
struct Fields {
    text: RwSignal<String>,
    min_words: RwSignal<String>,
    max_words: RwSignal<String>,
    allow_repeats: RwSignal<bool>,
    allow_incomplete: RwSignal<bool>,
    seed: RwSignal<String>,
    min_word_len: RwSignal<String>,
    max_word_len: RwSignal<String>,
    with: RwSignal<String>,
}

impl Fields {
    fn new(form: &FormState) -> Self {
        Self {
            text: RwSignal::new(form.text.clone()),
            min_words: RwSignal::new(form.min_words.clone()),
            max_words: RwSignal::new(form.max_words.clone()),
            allow_repeats: RwSignal::new(form.allow_repeats),
            allow_incomplete: RwSignal::new(form.allow_incomplete),
            seed: RwSignal::new(form.seed.clone()),
            min_word_len: RwSignal::new(form.min_word_len.clone()),
            max_word_len: RwSignal::new(form.max_word_len.clone()),
            with: RwSignal::new(form.with.clone()),
        }
    }

    fn get(self) -> FormState {
        FormState {
            text: self.text.get(),
            min_words: self.min_words.get(),
            max_words: self.max_words.get(),
            allow_repeats: self.allow_repeats.get(),
            allow_incomplete: self.allow_incomplete.get(),
            seed: self.seed.get(),
            min_word_len: self.min_word_len.get(),
            max_word_len: self.max_word_len.get(),
            with: self.with.get(),
        }
    }

    fn set(self, form: &FormState) {
        self.text.set(form.text.clone());
        self.min_words.set(form.min_words.clone());
        self.max_words.set(form.max_words.clone());
        self.allow_repeats.set(form.allow_repeats);
        self.allow_incomplete.set(form.allow_incomplete);
        self.seed.set(form.seed.clone());
        self.min_word_len.set(form.min_word_len.clone());
        self.max_word_len.set(form.max_word_len.clone());
        self.with.set(form.with.clone());
    }
}

/// Inputs are uncontrolled, so typing does not reset the caret. The URL effect writes them.
#[derive(Copy, Clone)]
struct Inputs {
    text: NodeRef<Input>,
    min_words: NodeRef<Input>,
    max_words: NodeRef<Input>,
    allow_repeats: NodeRef<Input>,
    allow_incomplete: NodeRef<Input>,
    seed: NodeRef<Input>,
    min_word_len: NodeRef<Input>,
    max_word_len: NodeRef<Input>,
    with: NodeRef<Input>,
}

impl Inputs {
    fn new() -> Self {
        Self {
            text: NodeRef::new(),
            min_words: NodeRef::new(),
            max_words: NodeRef::new(),
            allow_repeats: NodeRef::new(),
            allow_incomplete: NodeRef::new(),
            seed: NodeRef::new(),
            min_word_len: NodeRef::new(),
            max_word_len: NodeRef::new(),
            with: NodeRef::new(),
        }
    }

    fn write(self, form: &FormState) {
        #[cfg(target_arch = "wasm32")]
        {
            set_text(self.text, &form.text);
            set_text(self.min_words, &form.min_words);
            set_text(self.max_words, &form.max_words);
            set_checked(self.allow_repeats, form.allow_repeats);
            set_checked(self.allow_incomplete, form.allow_incomplete);
            set_text(self.seed, &form.seed);
            set_text(self.min_word_len, &form.min_word_len);
            set_text(self.max_word_len, &form.max_word_len);
            set_text(self.with, &form.with);
        }
        #[cfg(not(target_arch = "wasm32"))]
        let _ = form;
    }
}

#[cfg(target_arch = "wasm32")]
fn set_text(input: NodeRef<Input>, value: &str) {
    if let Some(element) = input.get() {
        element.set_value(value);
    }
}

#[cfg(target_arch = "wasm32")]
fn set_checked(input: NodeRef<Input>, value: bool) {
    if let Some(element) = input.get() {
        element.set_checked(value);
    }
}

#[component]
fn SearchPage() -> impl IntoView {
    let location = use_location();
    let url_query = location.search;
    let navigate = use_navigate();
    let rerun = Trigger::new();

    let initial = FormState::from_url_query(&url_query.get_untracked());
    let fields = Fields::new(&initial);
    let inputs = Inputs::new();
    let more = RwSignal::new(initial.has_more_options());
    let search = Search::new();
    search.preview(&url_query.get_untracked());

    Effect::new(move |_| {
        rerun.track();
        let query = url_query.get();
        let form = FormState::from_url_query(&query);
        fields.set(&form);
        inputs.write(&form);
        if form.has_more_options() {
            more.set(true);
        }
        search.start(&query);
    });

    let on_submit = move |event: leptos::web_sys::SubmitEvent| {
        event.prevent_default();
        let next = fields.get().to_url_query();
        if next == url_query.get() {
            rerun.notify();
            return;
        }
        let path = if next.is_empty() {
            "/".to_owned()
        } else {
            format!("/?{next}")
        };
        navigate(
            &path,
            NavigateOptions {
                resolve: false,
                scroll: false,
                ..NavigateOptions::default()
            },
        );
    };

    view! {
        <Title text=move || messages::title(&url_query.get())/>
        <header class="header">
            <div class="logo" aria-hidden="true"></div>
            <form method="get" action="/" on:submit=on_submit>
                <input
                    id="q"
                    name="q"
                    type="text"
                    placeholder="Александр Пушкин"
                    node_ref=inputs.text
                    value=initial.text.clone()
                    on:input=move |event| fields.text.set(event_target_value(&event))
                />
                <label for="wmin">"от"</label>
                <input
                    id="wmin"
                    name="wmin"
                    type="number"
                    inputmode="numeric"
                    placeholder="1"
                    node_ref=inputs.min_words
                    value=initial.min_words.clone()
                    on:input=move |event| fields.min_words.set(event_target_value(&event))
                />
                <label for="wmax">"до"</label>
                <input
                    id="wmax"
                    name="wmax"
                    type="number"
                    inputmode="numeric"
                    placeholder="10"
                    node_ref=inputs.max_words
                    value=initial.max_words.clone()
                    on:input=move |event| fields.max_words.set(event_target_value(&event))
                />
                <span>"слов"</span>
                <input id="submit" type="submit" value="Отправить"/>
                <button
                    id="stop"
                    type="button"
                    hidden=move || !matches!(search.status.get(), SearchStatus::Running { .. })
                    on:click=move |_| search.stop()
                >
                    "Стоп"
                </button>
                <button
                    id="more"
                    type="button"
                    class="toggle"
                    class:on=move || more.get()
                    aria-expanded=move || if more.get() { "true" } else { "false" }
                    on:click=move |_| more.update(|open| *open = !*open)
                >
                    "…"
                </button>
            </form>
        </header>
        <div class="header options" hidden=move || !more.get()>
            <label class="flag" class:on=move || fields.allow_repeats.get()>
                <input
                    id="dups"
                    name="dups"
                    type="checkbox"
                    node_ref=inputs.allow_repeats
                    checked=initial.allow_repeats
                    on:change=move |event| fields.allow_repeats.set(event_target_checked(&event))
                />
                "с повторениями"
            </label>
            <label class="flag" class:on=move || fields.allow_incomplete.get()>
                <input
                    id="inc"
                    name="inc"
                    type="checkbox"
                    node_ref=inputs.allow_incomplete
                    checked=initial.allow_incomplete
                    on:change=move |event| {
                        fields.allow_incomplete.set(event_target_checked(&event))
                    }
                />
                "неполные комбинации"
            </label>
            <label for="r">"ключ рандома"</label>
            <input
                id="r"
                name="r"
                type="number"
                inputmode="numeric"
                placeholder="0"
                node_ref=inputs.seed
                value=initial.seed.clone()
                on:input=move |event| fields.seed.set(event_target_value(&event))
            />
            <label for="lmin">"длина слов от"</label>
            <input
                id="lmin"
                name="lmin"
                type="number"
                inputmode="numeric"
                placeholder="1"
                node_ref=inputs.min_word_len
                value=initial.min_word_len.clone()
                on:input=move |event| fields.min_word_len.set(event_target_value(&event))
            />
            <label for="lmax">"до"</label>
            <input
                id="lmax"
                name="lmax"
                type="number"
                inputmode="numeric"
                placeholder="99"
                node_ref=inputs.max_word_len
                value=initial.max_word_len.clone()
                on:input=move |event| fields.max_word_len.set(event_target_value(&event))
            />
            <span>"символов"</span>
            <input
                id="with"
                name="with"
                type="text"
                placeholder="со словами"
                node_ref=inputs.with
                value=initial.with.clone()
                on:input=move |event| fields.with.set(event_target_value(&event))
            />
        </div>
        <noscript>
            <p class="status">"Для работы этой страницы нужен JavaScript: он показывает результаты по мере нахождения."</p>
        </noscript>
        <p id="status" class="status" aria-live="polite">
            {move || messages::status(&search.status.get())}
        </p>
        <ol id="matches" class="matches">
            <For each=move || search.batches.get() key=|batch| batch.id let(batch)>
                {batch
                    .matches
                    .iter()
                    .map(|line| view! { <li>{line.clone()}</li> })
                    .collect_view()}
            </For>
        </ol>
    }
}

fn stylesheet() -> &'static str {
    use std::sync::OnceLock;
    static STYLE: OnceLock<String> = OnceLock::new();
    STYLE.get_or_init(|| {
        format!(
            r#"
:root {{ color-scheme: light; }}
* {{ box-sizing: border-box; }}
body {{
    margin: 0;
    font: 16px/1.45 "Iowan Old Style", Palatino, Georgia, serif;
    color: #1c1c1c;
    background: #fff;
}}
.header, .options {{
    display: flex;
    flex-wrap: wrap;
    align-items: center;
    gap: 8px;
    padding: 8px;
}}
.header {{ background: #def7f6; }}
.options {{ background: #d3ebea; }}
.logo {{
    width: 40px;
    height: 32px;
    flex: none;
    background: url("data:image/png;base64,{logo}") center / cover no-repeat;
}}
form {{ display: flex; flex-wrap: wrap; align-items: center; gap: 8px; }}
input[type="text"], input[type="number"] {{
    border: 1px solid #222;
    background: #fff;
    font: inherit;
    padding: 2px 6px;
}}
#q, #with {{ width: 16rem; max-width: 100%; }}
input[type="number"] {{ width: 5rem; }}
input[type="submit"], button {{
    font: inherit;
    border: 1px solid #222;
    background: #fff;
    padding: 2px 10px;
    cursor: pointer;
}}
.toggle.on, .flag.on {{ background: yellow; }}
.flag {{ display: inline-flex; align-items: center; gap: 4px; padding: 2px 6px; }}
.matches {{ list-style: none; margin: 12px; padding: 0; }}
.matches li {{ padding: 1px 0; }}
.status {{ margin: 8px 12px; min-height: 1.4em; }}
[hidden] {{ display: none !important; }}
"#,
            logo = include_str!("logo.b64").trim()
        )
    })
}
