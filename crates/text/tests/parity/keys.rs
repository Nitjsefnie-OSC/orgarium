use super::{Case, aligned, ok};

pub fn enter_cases() -> Vec<Case> {
    let full = aligned("* TODO [#A] Plan the day", ":work:home:");
    let deep = aligned("** Plan", ":work:");
    let wide = aligned("* 進行 中", ":work:");
    let bare = aligned("* Plan", ":work:");
    let drawer = format!("{bare}\n:PROPERTIES:\n:ID: x\n:END:\nbody\n");
    let planning = format!("{bare}\nSCHEDULED: <2026-11-20 Fri>\n");
    let rows: [(&str, &[&'static str]); 12] = [
        (
            &format!("{full}\nbody\n"),
            &[
                "* TODO", " TODO", "TODO", "DO [", " [#A]", "[#A]", "A]", " Plan", "Plan", "lan",
                " the", "the", "  ", " :work", ":work", "ork:", ":home", "\nbody",
            ],
        ),
        (&format!("{deep}\n"), &["** Plan", "* Plan", " Plan", "an "]),
        (&format!("{wide}\n"), &["進", "行", " 中", "  "]),
        (&drawer, &["* Plan", "Plan", "an ", "  ", "ork", "\n:PROP"]),
        (&planning, &["* Plan", "an ", "ork", "\nSCHED"]),
        (
            "* Plan the day\n",
            &["* Plan", " Plan", "Plan", " the", "the", "\n"],
        ),
        ("* Plan  \n", &["an  ", "  \n", " \n", "\n"]),
        ("* TODO Plan\n", &["DO", "Plan", "\n"]),
        ("* :work:\n", &["* :", ":work", "ork", "\n"]),
        ("* TODO :work:\n", &["DO", ":work", "\n"]),
        ("* [#A] :work:\n", &["#A", ":work", "\n"]),
        ("- p\n- ab\n  more\n- z\n", &["- p", "- ab", "- z"]),
    ];
    rows.iter()
        .flat_map(|(text, places)| places.iter().map(move |&at| ok("return", text, at)))
        .collect()
}
