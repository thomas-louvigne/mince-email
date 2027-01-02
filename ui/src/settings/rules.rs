//! The rules that sort the mails: their list, in the order they are followed, and the form
//! of one. They are kept in `rules.yaml`, which may be written by hand too.

use crate::api::ask;
use crate::compose::focus_soon;
use crate::icons::icon;
use crate::search::{Filters, Said, Search};
use crate::state::{Answer, Ctx};
use leptos::html::Input;
use leptos::prelude::*;
use mince_core::mail::FolderKind;
use mince_core::rules::{change, read, summary, Change, Form as Filled, Line, Rule, LEAVES, MODES, MOVE, PLACES, WHOLE};
use mince_core::wire::{ConfigFile, Failure};
use serde_json::json;

/// The file, that held `was`, changed: what it holds now.
async fn keep(was: String, how: Change) -> Answer<String> {
    let text = change(&was, &how).map_err(|detail| Failure { key: "rules_wrong".into(), detail })?;
    ask::<()>("save_file", json!({ "which": ConfigFile::Rules, "was": was, "text": text })).await?;
    Ok(text)
}

#[component]
pub fn Rules() -> impl IntoView {
    let ctx = expect_context::<Ctx>();
    let file = RwSignal::new(None::<String>);
    // The rule changed with its place, or a new one; the file as it was then
    let form = RwSignal::new(None::<(String, Option<(usize, Rule)>)>);
    let gone = RwSignal::new(None::<usize>);
    let load = move || ctx.run(async move {
        let (_, text) = ask::<(String, String)>("edit_file", json!({ "which": ConfigFile::Rules })).await?;
        file.try_set(Some(text));
        Ok(())
    });
    // Back from the file changed by hand
    Effect::new(move |_| { ctx.tabs.with(|t| t.at()); load(); });
    let apply = move |how: Change| {
        let Some(was) = file.get_untracked() else { return };
        gone.set(None);
        ctx.run(async move {
            match keep(was, how).await { Ok(now) => { file.try_set(Some(now)); Ok(()) } Err(e) => { load(); Err(e) } }
        });
    };
    let open = move |rule: Option<(usize, Rule)>| { if let Some(text) = file.get_untracked() { gone.set(None); form.set(Some((text, rule))); focus_soon(".settings form input"); } };
    let line = move |at: usize, last: bool, rule: Rule| {
        let (name, does) = ctx.setup.with(|s| summary(&s.texts, &rule));
        let arrow = |sign: &'static str, off: bool, up: usize| {
            let label = ctx.with_values(if sign == "up" { "rule_up" } else { "rule_down" }, &[("name", &name)]);
            view! { <button class="tool" disabled=off aria-label=label.clone() title=label on:click=move |_| apply(Change::Up(up))>{icon(sign)}</button> }
        };
        let arrows = [arrow("up", at == 0, at), arrow("down", last, at + 1)];
        let (enabled, changed) = (rule.enabled, rule.clone());
        let toggled = Rule { enabled: !enabled, ..rule };
        let asked = move || gone.get() == Some(at);
        view! {
            <div class="option rule" class:off=!enabled>
                <label><input type="checkbox" title=ctx.t("rule_enabled") prop:checked=enabled on:change=move |_| apply(Change::Set(at, toggled.clone()))/><span><strong>{name.clone()}</strong><small>{does}</small></span></label>
                <Show when=asked fallback=move || { let changed = changed.clone(); view! {
                    <button on:click=move |_| open(Some((at, changed.clone())))>{ctx.t("change")}</button>
                    <button class="danger" on:click=move |_| { gone.set(Some(at)); focus_soon(".rule .keeps"); }>{ctx.t("remove")}</button>
                } }>
                    <span role="alert">{ctx.t("rule_delete_ask")}</span>
                    <button class="keeps" on:click=move |_| gone.set(None)>{ctx.t("no")}</button>
                    <button class="danger" on:click=move |_| apply(Change::Remove(at))>{ctx.t("yes")}</button>
                </Show>
                <span class="arrows">{arrows.collect_view()}</span>
            </div>
        }
    };
    let list = move || match file.get().map(|text| read(&text)) {
        None => ().into_any(),
        Some(Err(e)) => view! { <p class="status error" role="alert">{ctx.with_values("rules_wrong", &[("detail", &e)])}</p> }.into_any(),
        Some(Ok(all)) => {
            let last = all.len().saturating_sub(1);
            let none = all.is_empty().then(|| view! { <p class="empty">{ctx.t("rules_none")}</p> });
            view! {
                {none}{all.into_iter().enumerate().map(|(i, r)| line(i, i == last, r)).collect_view()}
                <button class="main" on:click=move |_| open(None)>{icon("add")}{ctx.t("rule_add")}</button>
            }.into_any()
        }
    };
    let close = move |now: Option<String>| { if now.is_some() { file.set(now); } form.set(None); };
    move || match form.get() {
        Some((text, rule)) => view! { <Form text rule close/> }.into_any(),
        None => view! { <p class="help">{ctx.t("rules_about")}</p>{list} }.into_any(),
    }
}

/// A search of the rule while it is typed.
#[derive(Clone, Copy)]
struct Typed { place: RwSignal<&'static str>, regex: RwSignal<bool>, text: RwSignal<String>, was: StoredValue<String> }

impl Typed {
    fn new(l: Line) -> Self { Self { place: RwSignal::new(l.place), regex: RwSignal::new(l.regex), text: RwSignal::new(l.text), was: StoredValue::new(l.was) } }

    fn line(self) -> Line { Line { place: self.place.get(), regex: self.regex.get(), text: self.text.get(), was: self.was.get_value() } }
}

/// Where to look, how, and the text; what it means is said under it.
#[component]
fn Asked(i: usize, line: Typed) -> impl IntoView {
    let ctx = expect_context::<Ctx>();
    let node = NodeRef::<Input>::new();
    let whole = move || line.place.get() == WHOLE;
    let verdict = Signal::derive(move || ctx.setup.with(|s| line.line().judged(&s.texts)));
    let place = move |ev| { let chosen = event_target_value(&ev); if let Some(p) = PLACES.into_iter().find(|p| *p == chosen) { line.place.set(p); } };
    let mode = move |regex: bool| {
        let text = untrack(|| line.line()).turned(regex);
        line.text.set(text);
        line.regex.set(regex);
        if let Some(n) = node.get_untracked() { let _ = n.focus(); }
    };
    let modes = [false, true].map(|regex| view! { <button type="button" aria-pressed=move || (line.regex.get() == regex).to_string() on:mousedown=|ev| ev.prevent_default() on:click=move |_| mode(regex)>{ctx.t(MODES[usize::from(regex)])}</button> });
    let example = move || if whole() { ctx.t("filter_from_typed") + "paul " + &ctx.t("filter_attachment_typed") } else if line.regex.get() { r"^\[SPAM\]".into() } else { "[SPAM]*".into() };
    let help = move || ctx.t(if whole() { "search_help" } else if line.regex.get() { "regex_example" } else { "line_stars_help" });
    let first = line.place.get_untracked();
    view! {
        <div class="option when"><label for=format!("when-{i}")>{ctx.t(if i == 0 { "rule_when" } else { "rule_or_when" })}</label>
            <Search stays=true>
                <div class="asked">
                    <select aria-label=ctx.t("line_place") on:change=place>{PLACES.map(|p| view! { <option value=p selected=p == first>{ctx.t(p)}</option> }).collect_view()}</select>
                    <span class="modes" role="group" aria-label=ctx.t("line_mode") hidden=whole>{modes.collect_view()}</span>
                </div>
                <input id=format!("when-{i}") type="text" node_ref=node spellcheck="false" autocomplete="off" placeholder=example prop:value=line.text on:input=move |ev| line.text.set(event_target_value(&ev))/>
                <Said verdict/>
                <p class="help hint">{help}</p>
                <Show when=whole><Filters text=line.text node typed=|| ()/></Show>
            </Search>
        </div>
    }
}

/// `text`: the file as it was; `close` is given what it holds now, when the rule is kept.
#[component]
fn Form(text: String, rule: Option<(usize, Rule)>, close: impl Fn(Option<String>) + Copy + Send + Sync + 'static) -> impl IntoView {
    let ctx = expect_context::<Ctx>();
    let at = rule.as_ref().map(|(at, _)| *at);
    let filled = Filled::new(rule.as_ref().map(|(_, r)| r));
    let when = RwSignal::new(filled.when.iter().cloned().map(Typed::new).collect::<Vec<_>>());
    // Always an empty line for another search
    // It lives as long as the form, not until the effect runs again
    let owner = Owner::current();
    Effect::new(move |_| if when.with(|w| w.last().is_none_or(|l| !l.text.with(String::is_empty))) {
        let line = owner.as_ref().map(|o| o.with(|| Typed::new(Line::default())));
        when.update(|w| w.extend(line));
    });
    let moves = filled.leaves == MOVE;
    let form = RwSignal::new(filled);
    let to_folder = RwSignal::new(moves);
    let submit = move |ev: web_sys::SubmitEvent| {
        ev.prevent_default();
        form.update_untracked(|f| f.when = when.with_untracked(|w| w.iter().map(|l| untrack(|| l.line())).collect()));
        let rule = match form.with_untracked(|f| ctx.setup.with_untracked(|s| f.rule(&s.texts))) { Ok(r) => r, Err((key, detail)) => return ctx.fail_with(key, &detail) };
        let (was, how) = (text.clone(), match at { Some(at) => Change::Set(at, rule), None => Change::Add(rule) });
        ctx.run(async move {
            let now = keep(was, how).await?;
            close(Some(now));
            ctx.say(ctx.t("rule_saved"));
            Ok(())
        });
    };
    let field = move |key: &'static str, value: String, set: fn(&mut Filled, String)| view! {
        <label class="option"><span>{ctx.t(key)}</span><input type="text" spellcheck="false" list=(key == "rule_folder").then_some("folders") value=value on:input=move |ev| form.update_untracked(|f| set(f, event_target_value(&ev)))/></label>
    };
    let tick = move |key: &'static str, on: bool, set: fn(&mut Filled, bool)| view! {
        <label class="option"><span>{ctx.t(key)}</span><input type="checkbox" prop:checked=on on:change=move |ev| form.update_untracked(|f| set(f, event_target_checked(&ev)))/></label>
    };
    let f = form.get_untracked();
    let leaves = f.leaves;
    let choose = move |ev| {
        let chosen = event_target_value(&ev);
        if let Some(l) = LEAVES.into_iter().find(|l| *l == chosen) { form.update_untracked(|f| f.leaves = l); to_folder.set(l == MOVE); }
    };
    let folders = ctx.folders.with_untracked(|all| { let mut names: Vec<String> = all.iter().filter(|f| f.kind == FolderKind::Other).map(|f| f.label.clone()).collect(); names.sort(); names.dedup(); names });
    view! {
        <form class="rule-form" on:submit=submit>
            {field("rule_name", f.name, |f, v| f.name = v)}
            <For each=move || when.get().into_iter().enumerate() key=|(i, _)| *i children=|(i, line)| view! { <Asked i line/> }/>
            <p class="help">{ctx.t("rule_when_help")}</p>
            <h3>{ctx.t("rule_then")}</h3>
            {field("rule_tags", f.tags, |f, v| f.tags = v)}
            {tick("rule_read", f.read, |f, on| f.read = on)}
            {tick("rule_star", f.star, |f, on| f.star = on)}
            <label class="option"><span>{ctx.t("rule_leaves")}</span><select on:change=choose>{LEAVES.map(|l| view! { <option value=l selected=l == leaves>{ctx.t(l)}</option> }).collect_view()}</select></label>
            <div hidden=move || !to_folder.get()>{field("rule_folder", f.folder, |f, v| f.folder = v)}</div>
            <datalist id="folders">{folders.into_iter().map(|name| view! { <option value=name></option> }).collect_view()}</datalist>
            {tick("rule_stop", f.stop, |f, on| f.stop = on)}
            {tick("rule_enabled", f.enabled, |f, on| f.enabled = on)}
            <div class="toolbar"><button type="submit" class="main">{ctx.t("save")}</button><button type="button" on:click=move |_| close(None)>{ctx.t("cancel")}</button></div>
        </form>
    }
}
