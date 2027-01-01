//! Interface usage shares in subsystem-cohesion findings.
use super::tests::{has_remainder, run, scene, settings};
use super::*;

/// Base has no subsystems. Head adds two parts with three exports in total and one subsystem per user.
/// Shared users also belong to the target subsystem. Each call specifies a user, part module index (0 or 2)
/// and method.
fn shares_scene(users: &[&str], shared: &[&str], calls: &[(&str, usize, &str)]) -> (Snapshot, Snapshot) {
    let mut names = vec!["А", "АКлиент", "Б", "БКлиент"];
    names.extend_from_slice(users);
    let mut base = scene(&names, &[]);
    base.subsystems.clear();
    let mut placed = vec!["А", "АКлиент", "Б", "БКлиент"];
    placed.extend_from_slice(shared);
    let mut head = scene(&names, &placed);
    let export = |name: &str| Method {
        name: name.into(),
        export: true,
        ..Default::default()
    };
    head.modules[0].methods = vec![export("Пуск"), export("Стоп")];
    head.modules[2].methods = vec![export("Пуск")];
    for user in users {
        head.subsystems.push(Subsystem {
            project: "Рабочий".into(),
            path: (*user).into(),
            name: (*user).into(),
            content: vec![format!("CommonModule.{user}")],
            ..Default::default()
        });
    }
    for (user, to, method) in calls {
        let from = names.iter().position(|n| n == user).unwrap();
        head.edges.push(Edge {
            kind: EdgeKind::Call,
            from_module: Some(head.modules[from].key.clone()),
            to: Target::Internal {
                module: head.modules[*to].key.clone(),
                method: (*method).into(),
            },
            ..Default::default()
        });
    }
    (base, head)
}
fn cohesion_message(base: &Snapshot, head: &Snapshot) -> String {
    let result = run(base, head, &settings(), &DiffResult::default());
    result
        .findings
        .iter()
        .find(|f| f.rule == "subsystem-cohesion")
        .unwrap()
        .message
        .clone()
}

#[test]
fn cohesion_shares_print_the_unit_words_once_and_the_second_part_uses_the_short_form() {
    // The first user calls two of three methods and the second calls one.
    let (base, head) = shares_scene(
        &["Первый", "Второй"],
        &[],
        &[
            ("Первый", 0, "Пуск"),
            ("Первый", 0, "Стоп"),
            ("Второй", 2, "Пуск"),
        ],
    );
    let message = cohesion_message(&base, &head);
    assert!(
        message.contains(
            "2 objects (`А`, `АКлиент`, common stem `А`). Used by: `Первый` (2 of 3 subsystem interface methods); 2 objects (`Б`, `БКлиент`, common stem `Б`). Used by: `Второй` (1 of 3)."
        ),
        "{message}"
    );
    assert_eq!(
        message.matches("subsystem interface methods").count(),
        1,
        "{message}"
    );
}

#[test]
fn cohesion_one_user_of_both_parts_gets_the_share_at_each_part_and_the_unit_words_once() {
    // The first user calls both exports. Show 2 of 2 for each part.
    let (base, head) = shares_scene(&["Первый"], &[], &[("Первый", 0, "Пуск"), ("Первый", 2, "Пуск")]);
    let message = cohesion_message(&base, &head);
    assert!(
        message.contains(
            "Used by: `Первый` (2 of 2 subsystem interface methods); 2 objects (`Б`, `БКлиент`, common stem `Б`). Used by: `Первый` (2 of 2)."
        ),
        "{message}"
    );
    assert_eq!(
        message.matches("subsystem interface methods").count(),
        1,
        "{message}"
    );
    assert!(!message.contains("Consider separating them"), "{message}");
}

#[test]
fn cohesion_user_without_a_graph_edge_has_no_share_and_does_not_take_the_unit_words() {
    // The shared user calls internally and has no graph edge to the subsystem but still uses the part. More
    // calls place this user first.
    let (base, head) = shares_scene(
        &["Первый", "Первый2"],
        &["Первый2"],
        &[
            ("Первый", 0, "Пуск"),
            ("Первый2", 0, "Пуск"),
            ("Первый2", 0, "Пуск"),
        ],
    );
    let message = cohesion_message(&base, &head);
    // One export requires the singular form.
    assert!(
        message.contains("Used by: `Первый2`, `Первый` (1 of 1 subsystem interface method)"),
        "{message}"
    );
}

#[test]
fn cohesion_two_users_of_one_part_keep_the_unit_words_once_and_the_short_form_for_the_rest() {
    let (base, head) = shares_scene(
        &["Один", "Два", "Три"],
        &[],
        &[("Один", 0, "Пуск"), ("Два", 0, "Стоп"), ("Три", 2, "Пуск")],
    );
    let message = cohesion_message(&base, &head);
    // Three exports. Two users of the first part tie at one site each, so sort by key. The third user calls
    // the second part.
    assert!(
        message.contains("Used by: `Два` (1 of 3 subsystem interface methods), `Один` (1 of 3);"),
        "{message}"
    );
    assert!(message.contains("Used by: `Три` (1 of 3)."), "{message}");
    assert_eq!(
        message.matches("subsystem interface methods").count(),
        1,
        "{message}"
    );
}

#[test]
fn cohesion_long_names_keep_a_share_at_every_shown_user_within_six_hundred_characters() {
    let users: Vec<String> = (1..=6)
        .map(|n| format!("Пользователь{n}ОченьДлиннойПодписьюДляПроверкиПределаТекста"))
        .collect();
    let refs: Vec<&str> = users.iter().map(String::as_str).collect();
    let calls: Vec<(&str, usize, &str)> = refs
        .iter()
        .enumerate()
        .map(|(i, user)| (*user, if i < 3 { 0 } else { 2 }, "Пуск"))
        .collect();
    let (base, head) = shares_scene(&refs, &[], &calls);
    let message = cohesion_message(&base, &head);
    assert!(
        message.chars().count() <= 600,
        "{}: {message}",
        message.chars().count()
    );
    // Each user calls one of two exports. Shorten lists to fit 600 characters while keeping shares for
    // every visible user.
    let shown = users
        .iter()
        .filter(|user| message.contains(user.as_str()))
        .count();
    assert!((2..6).contains(&shown), "{shown}: {message}");
    assert_eq!(message.matches(" (1 of 2)").count() + 1, shown, "{message}");
    assert_eq!(
        message.matches("(1 of 2 subsystem interface methods)").count(),
        1,
        "{message}"
    );
    assert!(has_remainder(&message), "{message}");
}

#[test]
fn cohesion_drops_every_share_when_the_text_fits_only_without_them() {
    // Choose a label that fits the shortest lists within 600 characters only when shares are omitted.
    let long = format!("Первый{}", "Д".repeat(272));
    let (base, head) = shares_scene(
        &[&long, "Второй"],
        &[],
        &[(&long, 0, "Пуск"), ("Второй", 2, "Пуск")],
    );
    let message = cohesion_message(&base, &head);
    let fixed = |added: &str, user: &str| {
        format!(
            "Subsystem `Подсистема`: subsystem gained unrelated parts. Added: {added}. Parts: 2 objects (`А` and 1 more). Used by: {user} and 1 more. Different subsystems use different parts. Consider separating them. Action: move the related part to a separate subsystem or remove the unrelated object."
        )
    };
    // Even one added name and one part exceed 600 characters with shares.
    let smallest_with_share = fixed(
        "`А` and 3 more",
        &format!("`{long}` (1 of 2 subsystem interface methods)"),
    );
    assert!(
        smallest_with_share.chars().count() > 600,
        "{}",
        smallest_with_share.chars().count()
    );
    // Retry without shares from the largest limits, with three names and one part.
    let without = fixed("`А`, `АКлиент`, `Б` and 1 more", &format!("`{long}`"));
    assert!(without.chars().count() <= 600, "{}", without.chars().count());
    assert_eq!(message, without);
}

#[test]
fn cohesion_with_unfit_text_even_without_shares_keeps_the_old_shortened_text() {
    // A longer label overflows even the shortest lists without shares. The fallback truncates the text
    // after the position where a share would appear.
    let long = format!("Первый{}", "Д".repeat(332));
    let (base, head) = shares_scene(
        &[&long, "Второй"],
        &[],
        &[(&long, 0, "Пуск"), ("Второй", 2, "Пуск")],
    );
    let message = cohesion_message(&base, &head);
    assert!(message.chars().count() <= 600, "{message}");
    // Confirm that the fallback truncated the text.
    assert!(message.ends_with("... - see the full architecture map"), "{message}");
    assert!(
        message.starts_with(&format!(
            "Subsystem `Подсистема`: subsystem gained unrelated parts. Added: `А` and 3 more. Parts: 2 objects (`А` and 1 more). Used by: `{long}` and 1 more. Different subsystems use different parts"
        )),
        "{message}"
    );
    assert!(!message.contains("(1 of"), "{message}");
    assert!(!message.contains("subsystem interface"), "{message}");
}
