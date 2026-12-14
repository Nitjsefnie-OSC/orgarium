use crate::Rng;
use crate::rng::fuzz_seed;
use crate::run::quietly;
use std::fmt::Debug;

/// One step as a rule sees it.
pub struct Transition<'a, M, S, E> {
    pub before: &'a M,
    pub step: &'a S,
    pub effects: &'a [E],
    pub after: &'a M,
}

pub type Rule<M, S, E> = (
    &'static str,
    fn(&Transition<'_, M, S, E>) -> Result<(), String>,
);

/// Random steps through real code, with named rules checked after each one.
/// `apply` takes any step in any state: one that cannot happen now does nothing,
/// so a shrunk sequence never runs what could not happen.
pub struct Machine<M: 'static, S: 'static, E: 'static> {
    pub open: fn(&mut Rng) -> M,
    pub choose: fn(&M, &mut Rng) -> S,
    pub apply: fn(&mut M, &S) -> Vec<E>,
    pub rules: &'static [Rule<M, S, E>],
}

#[derive(Debug)]
struct Broken {
    at: usize,
    rule: &'static str,
    why: String,
}

impl<M: Clone + Debug, S: Clone + Debug, E> Machine<M, S, E> {
    pub fn explore(&self, what: &str, cases: usize, length: usize) {
        for case in 0..cases {
            let mut rng = Rng::new(case as u64);
            let start = (self.open)(&mut rng);
            let (mut now, mut steps) = (start.clone(), Vec::with_capacity(length));
            for at in 0..length {
                let step = (self.choose)(&now, &mut rng);
                let broken = self.step(&mut now, at, &step);
                steps.push(step);
                if let Err(b) = broken {
                    let found = steps.len();
                    let steps = self.shrink(&start, steps, b.rule);
                    panic!(
                        "{what}: {}",
                        self.report(
                            &start,
                            &steps,
                            &format!(
                                "case {case} (FUZZ_SEED={}), shrunk from {found} steps to {}",
                                fuzz_seed(),
                                steps.len()
                            )
                        )
                    );
                }
            }
        }
    }

    pub fn replay(&self, start: M, steps: &[S]) {
        if self.run(&start, steps).is_err() {
            panic!("{}", self.report(&start, steps, "replayed"));
        }
    }

    fn step(&self, now: &mut M, at: usize, step: &S) -> Result<(), Broken> {
        let before = now.clone();
        let broken = |rule, why| Broken { at, rule, why };
        let effects = quietly(|| (self.apply)(now, step)).map_err(|why| broken("no panic", why))?;
        let t = Transition {
            before: &before,
            step,
            effects: &effects,
            after: now,
        };
        for &(rule, check) in self.rules {
            quietly(|| check(&t))
                .and_then(|r| r)
                .map_err(|why| broken(rule, why))?;
        }
        Ok(())
    }

    fn run(&self, start: &M, steps: &[S]) -> Result<(), Broken> {
        let mut now = start.clone();
        steps
            .iter()
            .enumerate()
            .try_for_each(|(at, step)| self.step(&mut now, at, step))
    }

    /// Cuts chunks of steps, halving the chunk, and keeps a cut only if the same rule still fails.
    fn shrink(&self, start: &M, mut steps: Vec<S>, rule: &str) -> Vec<S> {
        let mut chunk = steps.len();
        while chunk > 0 {
            let mut at = 0;
            while at < steps.len() {
                let mut shorter = steps.clone();
                shorter.drain(at..(at + chunk).min(steps.len()));
                match self.run(start, &shorter) {
                    Err(b) if b.rule == rule => {
                        shorter.truncate(b.at + 1);
                        steps = shorter;
                    }
                    _ => at += chunk,
                }
            }
            chunk /= 2;
        }
        steps
    }

    fn report(&self, start: &M, steps: &[S], how: &str) -> String {
        let Err(b) = self.run(start, steps) else {
            return format!("{how}: the steps no longer fail");
        };
        let mut out = format!("{}: {}\n  {how}:\n    from {start:?}", b.rule, b.why);
        for step in steps {
            out.push_str(&format!("\n    {step:?}"));
        }
        out
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[derive(Clone, Debug, PartialEq)]
    enum Step {
        Up,
        Down,
    }

    fn apply(n: &mut i64, step: &Step) -> Vec<()> {
        *n += if *step == Step::Up { 1 } else { -1 };
        Vec::new()
    }

    const RULES: &[Rule<i64, Step, ()>] = &[
        ("never three", |t| match *t.after {
            3 => Err("three".into()),
            _ => Ok(()),
        }),
        ("never below zero", |t| match *t.after {
            n if n < 0 => Err(format!("{n}")),
            _ => Ok(()),
        }),
    ];

    const COUNTER: Machine<i64, Step, ()> = Machine {
        open: |_| 0,
        choose: |_, _| Step::Up,
        apply,
        rules: RULES,
    };

    #[test]
    fn a_failure_shrinks_to_its_shortest_steps() {
        let steps = [
            Step::Down,
            Step::Up,
            Step::Up,
            Step::Down,
            Step::Up,
            Step::Up,
            Step::Up,
        ];
        let steps = COUNTER.shrink(&1, steps.to_vec(), "never three");
        assert_eq!(steps, [Step::Up, Step::Up]);
    }

    #[test]
    fn a_cut_that_breaks_another_rule_is_not_kept() {
        use Step::{Down, Up};
        let steps = COUNTER.shrink(&0, vec![Up, Up, Down, Down, Up, Up, Up], "never three");
        assert_eq!(steps, [Up, Up, Up]);
    }

    #[test]
    fn a_report_names_the_rule_and_lists_the_steps() {
        let report = quietly(|| COUNTER.explore("counter", 1, 10)).unwrap_err();
        assert!(report.contains("counter: never three: three"), "{report}");
        assert!(report.contains("shrunk from 3 steps to 3"), "{report}");
        assert!(
            report.ends_with("from 0\n    Up\n    Up\n    Up"),
            "{report}"
        );
    }
}
