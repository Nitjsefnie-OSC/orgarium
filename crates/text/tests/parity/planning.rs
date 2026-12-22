use super::{Case, Exception, ok};

const SCHEDULED: &str = "SCHEDULED: <2026-11-25 Wed>";
const DEADLINE: &str = "DEADLINE: <2026-11-28 Sat>";
const CLOSED: &str = "CLOSED: [2026-11-20 Fri 08:00]";
const ODD: &str = "  SCHEDULED: <2025-05-28  Wed>\tDEADLINE:  <2025-05-28 Wed 23:00> ";

fn orders() -> Vec<Vec<&'static str>> {
    let mut orders: Vec<Vec<&str>> = vec![Vec::new()];
    let mut n = 0;
    while n < orders.len() {
        for item in [SCHEDULED, DEADLINE, CLOSED] {
            if !orders[n].contains(&item) {
                let mut longer = orders[n].clone();
                longer.push(item);
                orders.push(longer);
            }
        }
        n += 1;
    }
    orders
}

fn planned(command: &'static str, line: &str) -> Case {
    ok(command, &format!("* Task\n{line}\nBody\n"), "Task")
}

pub fn cases() -> Vec<Case> {
    let mut cases = vec![planned("schedule", ODD), planned("deadline", ODD)];
    for order in orders() {
        for (command, removed) in [
            ("schedule", None),
            ("deadline", None),
            ("unschedule", Some(SCHEDULED)),
            ("undeadline", Some(DEADLINE)),
        ] {
            let joins = order.len() == 3 && removed == Some(order[1]);
            if order.is_empty() {
                cases.push(ok(command, "* Task\nBody\n", "Task"));
            } else if !joins {
                cases.push(planned(command, &order.join(" ")));
            }
        }
    }
    cases
}

pub fn exceptions() -> Vec<Exception> {
    let joined = "Org joins the items around a removed one; the app keeps a space between them";
    [
        (
            "unschedule",
            [DEADLINE, SCHEDULED, CLOSED],
            "* Task\nDEADLINE: <2026-11-28 Sat> CLOSED: [2026-11-20 Fri 08:00]\nBody\n",
        ),
        (
            "unschedule",
            [CLOSED, SCHEDULED, DEADLINE],
            "* Task\nCLOSED: [2026-11-20 Fri 08:00] DEADLINE: <2026-11-28 Sat>\nBody\n",
        ),
        (
            "undeadline",
            [SCHEDULED, DEADLINE, CLOSED],
            "* Task\nSCHEDULED: <2026-11-25 Wed> CLOSED: [2026-11-20 Fri 08:00]\nBody\n",
        ),
        (
            "undeadline",
            [CLOSED, DEADLINE, SCHEDULED],
            "* Task\nCLOSED: [2026-11-20 Fri 08:00] SCHEDULED: <2026-11-25 Wed>\nBody\n",
        ),
    ]
    .into_iter()
    .map(|(command, order, app)| (planned(command, &order.join(" ")), app, joined))
    .collect()
}
