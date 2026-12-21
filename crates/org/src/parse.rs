use crate::containers::{Containers, text_column};
use crate::lines::*;
use org_model::*;

pub struct Context {
    pub todo: Option<Vec<String>>,
    pub top_level: bool,
}

#[derive(Clone, Copy)]
struct Place<'a> {
    after_heading: bool,
    properties: bool,
    open: &'a Containers,
}

impl Context {
    pub fn of(doc: &Document) -> Self {
        Self {
            todo: Some(crate::TodoKeywords::of(doc).words()),
            top_level: true,
        }
    }
}

pub fn interpret_headings(doc: &mut Document, todo: &[String]) {
    for b in &mut doc.blocks {
        if let BlockKind::Heading(h) = &mut b.kind {
            *h = crate::heading::heading(without_newline(&b.source), h.level, todo);
        }
    }
}

pub fn blocks(lines: &[&str], cx: &Context) -> Document {
    let mut doc = Document {
        final_newline: true,
        ..Document::default()
    };
    let mut i = 0;
    while i < lines.len() && blank(lines[i]) {
        doc.leading.push_str(lines[i]);
        i += 1;
    }
    let mut open = Containers::default();
    blocks_until(lines, i, cx, &mut doc, &mut open, &mut |_, _, _| false);
    doc
}

pub fn blocks_until(
    lines: &[&str],
    mut i: usize,
    cx: &Context,
    doc: &mut Document,
    open: &mut Containers,
    stop: &mut dyn FnMut(usize, &[Block], &Containers) -> bool,
) -> usize {
    let mut read = doc.blocks.len();
    while i < lines.len() {
        doc.blocks[read..].iter().for_each(|b| open.read(b));
        read = doc.blocks.len();
        if stop(i, &doc.blocks, open) {
            break;
        }
        if let Some(end) = container_end(lines, i) {
            let inner = Context {
                todo: cx.todo.clone(),
                top_level: false,
            };
            let body = blocks(&lines[i + 1..end], &inner);
            doc.blocks.push(Block {
                kind: BlockKind::Begin(Fence::new(without_newline(lines[i]))),
                source: lines[i].to_owned(),
                trailing: body.leading,
            });
            doc.blocks.extend(body.blocks);
            let mut trailing = String::new();
            i = end + 1;
            while i < lines.len() && blank(lines[i]) {
                trailing.push_str(lines[i]);
                i += 1;
            }
            doc.blocks.push(Block {
                kind: BlockKind::End(Fence::new(without_newline(lines[end]))),
                source: lines[end].to_owned(),
                trailing,
            });
            continue;
        }
        let last = doc.blocks.last();
        let tight = last.is_some_and(|b| b.trailing.is_empty());
        let after_heading = tight && last.is_some_and(|b| matches!(b.kind, BlockKind::Heading(_)));
        let after_planning = tight
            && last.is_some_and(|b| matches!(b.kind, BlockKind::Planning(_)))
            && doc.blocks.len() >= 2
            && matches!(doc.blocks[doc.blocks.len() - 2].kind, BlockKind::Heading(_));
        let top = cx.top_level && file_properties_may_follow(&doc.blocks);
        let place = Place {
            after_heading,
            properties: after_heading || after_planning || top,
            open,
        };
        let (kind, used) = element(lines, i, place, cx);
        let source = lines[i..i + used].concat();
        i += used;
        let mut trailing = String::new();
        while i < lines.len() && blank(lines[i]) {
            trailing.push_str(lines[i]);
            i += 1;
        }
        doc.blocks.push(Block {
            kind,
            source,
            trailing,
        });
    }
    i
}

/// As Org's `top-comment` mode allows.
pub(crate) fn file_properties_may_follow(blocks: &[Block]) -> bool {
    match blocks {
        [] => true,
        [b] => matches!(&b.kind, BlockKind::Literal(l) if l.kind == LiteralKind::Comment),
        _ => false,
    }
}

const VERBATIM: [&str; 5] = ["src", "example", "export", "comment", "verse"];

fn container_end(lines: &[&str], i: usize) -> Option<usize> {
    match opener(split_indent(lines[i]).1) {
        Some(Opener::Block(name)) if VERBATIM.contains(&name.as_str()) => None,
        Some(open @ Opener::Block(_)) => block_end(lines, i, &open),
        _ => None,
    }
}

pub(crate) fn block_end(lines: &[&str], i: usize, open: &Opener) -> Option<usize> {
    match open {
        Opener::Dynamic => find(lines, i + 1, |l| {
            l.to_ascii_lowercase().starts_with("#+end:")
        }),
        Opener::Block(name) => {
            let close = format!("#+end_{name}");
            find(lines, i + 1, |l| l.trim_end().eq_ignore_ascii_case(&close))
        }
        _ => None,
    }
}

fn literal(kind: LiteralKind, lines: &[&str]) -> BlockKind {
    BlockKind::Literal(Literal {
        kind,
        text: lines.concat(),
    })
}

fn run(lines: &[&str], i: usize, test: impl Fn(&str) -> bool) -> usize {
    lines[i..]
        .iter()
        .take_while(|l| test(split_indent(l).1))
        .count()
}

fn element(lines: &[&str], i: usize, place: Place, cx: &Context) -> (BlockKind, usize) {
    let line = without_newline(lines[i]);
    let (indent, rest) = split_indent(line);
    if let Some(level) = heading(line) {
        return (
            BlockKind::Heading(match &cx.todo {
                Some(todo) => crate::heading::heading(line, level, todo),
                None => crate::heading::unread(level),
            }),
            1,
        );
    }
    if place.after_heading
        && let Some(p) = planning(indent, rest)
    {
        return (BlockKind::Planning(p), 1);
    }
    if let Some(found) = drawer(lines, i, place) {
        return found;
    }
    let opens = opener(rest);
    if opens == Some(Opener::Dynamic)
        && let Some(end) = block_end(lines, i, &Opener::Dynamic)
    {
        return (literal(LiteralKind::Dynamic, &lines[i..=end]), end - i + 1);
    }
    if let Some(open @ Opener::Block(name)) = &opens
        && VERBATIM.contains(&name.as_str())
        && let Some(end) = block_end(lines, i, open)
    {
        let v = Verbatim {
            open: line.to_owned(),
            body: Rich::plain(
                lines[i + 1..end]
                    .concat()
                    .strip_suffix('\n')
                    .unwrap_or_default(),
            ),
            close: without_newline(lines[end]).to_owned(),
        };
        return (BlockKind::Verbatim(v), end - i + 1);
    }
    if let Some((key, gap, value)) = keyword(rest) {
        if key.eq_ignore_ascii_case("title") {
            let title = Title {
                indent: indent.into(),
                key: key.into(),
                gap: gap.into(),
                text: crate::inline::parse(value),
            };
            return (BlockKind::Title(title), 1);
        }
        let kw = Keyword {
            indent: indent.into(),
            key: key.into(),
            gap: gap.into(),
            value: Rich::plain(value),
        };
        return (BlockKind::Keyword(kw), 1);
    }
    if comment(rest) {
        let n = run(lines, i, comment);
        return (literal(LiteralKind::Comment, &lines[i..i + n]), n);
    }
    if let Some(Opener::Latex(name)) = opens
        && let Some(end) = find(lines, i, |l| latex_end(l, name))
    {
        return (literal(LiteralKind::LatexEnv, &lines[i..=end]), end - i + 1);
    }
    if rest.starts_with('|') {
        return table(lines, i, indent, place.open);
    }
    if rule(rest) {
        return (literal(LiteralKind::Rule, &lines[i..=i]), 1);
    }
    if fixed_width(rest) {
        let n = run(lines, i, fixed_width);
        return (literal(LiteralKind::FixedWidth, &lines[i..i + n]), n);
    }
    if rest.starts_with("CLOCK:") {
        return (literal(LiteralKind::Clock, &lines[i..=i]), 1);
    }
    if line.starts_with("%%(") {
        return (literal(LiteralKind::Diary, &lines[i..=i]), 1);
    }
    if let Some(found) = footnote(lines, i, place.open) {
        return found;
    }
    if let Some(marker) = list_marker(indent, rest) {
        return list_item(lines, i, indent, rest, marker, place.open);
    }
    paragraph(lines, i, place.open)
}

/// Org's sections end every element at a heading.
fn find(lines: &[&str], from: usize, test: impl Fn(&str) -> bool) -> Option<usize> {
    (from..lines.len())
        .take_while(|&j| heading(lines[j]).is_none())
        .find(|&j| test(without_newline(lines[j]).trim_start()))
}

fn planning(indent: &str, rest: &str) -> Option<Planning> {
    let mut items = Vec::new();
    let mut s = rest;
    loop {
        let trimmed = s.trim_start();
        if trimmed.is_empty() {
            break;
        }
        let (kind, after) = [
            ("SCHEDULED:", PlanningKind::Scheduled),
            ("DEADLINE:", PlanningKind::Deadline),
            ("CLOSED:", PlanningKind::Closed),
        ]
        .into_iter()
        .find_map(|(p, k)| trimmed.strip_prefix(p).map(|a| (k, a)))?;
        let at = after.trim_start();
        let (stamp, len) = crate::time::parse(at)?;
        let offset = |part: &str| indent.len() + rest.len() - part.len();
        items.push(PlanningItem {
            kind,
            stamp,
            range: offset(trimmed)..offset(at) + len,
            date: offset(at)..offset(at) + len,
        });
        s = &at[len..];
    }
    let body = rest.trim_end();
    (!items.is_empty()).then(|| Planning {
        indent: indent.into(),
        items,
        trailing_space: rest[body.len()..].into(),
    })
}

fn drawer(lines: &[&str], i: usize, place: Place) -> Option<(BlockKind, usize)> {
    let (indent, rest) = split_indent(lines[i]);
    let name = drawer_name(rest)?;
    let end = drawer_close(lines, i, place.open)?;
    let body_lines = &lines[i + 1..end];
    let props = (place.properties && name.eq_ignore_ascii_case("properties")).then(|| {
        body_lines
            .iter()
            .map(|l| property(l))
            .collect::<Option<Vec<_>>>()
    });
    let body = match props.flatten() {
        Some(p) => DrawerBody::Properties(p),
        None => DrawerBody::Lines(body_lines.concat()),
    };
    let d = Drawer {
        indent: indent.into(),
        name: name.into(),
        body,
        close: without_newline(lines[end]).into(),
    };
    Some((BlockKind::Drawer(d), end - i + 1))
}

fn drawer_close(lines: &[&str], i: usize, open: &Containers) -> Option<usize> {
    let end = (i + 1..lines.len())
        .take_while(|&j| heading(lines[j]).is_none())
        .find(|&j| drawer_end(lines[j]))?;
    open.reach(lines, i, end).then_some(end)
}

/// As `org-property-drawer-re`; the shortest key that fits, as `org-property-re` takes it.
fn property(line: &str) -> Option<Property> {
    let (_, rest) = split_indent(without_newline(line));
    let rest = rest.strip_suffix('\r').unwrap_or(rest);
    let inner = rest.strip_prefix(':')?;
    let blank = |c: char| c == ' ' || c == '\t';
    let colon = (inner.match_indices(':'))
        .map(|(p, _)| p)
        .take_while(|&p| !inner[..p].contains(blank))
        .find(|&p| p > 0 && inner[p + 1..].chars().next().is_none_or(blank))?;
    let after = &inner[colon + 1..];
    let value = after.trim_start_matches([' ', '\t']);
    Some(Property {
        key: inner[..colon].into(),
        gap: after[..after.len() - value.len()].into(),
        value: value.trim_end_matches([' ', '\t']).into(),
    })
}

fn table(lines: &[&str], i: usize, indent: &str, open: &Containers) -> (BlockKind, usize) {
    let item = open.item(lines[i]);
    let rows = lines[i..]
        .iter()
        .take_while(|l| split_indent(l).1.starts_with('|'))
        .take_while(|l| item.is_none_or(|own| text_column(l) > own))
        .count();
    let formulas = lines[i + rows..]
        .iter()
        .take_while(|l| {
            split_indent(l)
                .1
                .to_ascii_lowercase()
                .starts_with("#+tblfm:")
        })
        .map(|l| without_newline(l).to_owned())
        .collect::<Vec<_>>();
    let table_rows: Vec<_> = lines[i..i + rows]
        .iter()
        .map(|l| crate::table::parse_row(l))
        .collect();
    let rule_columns = if table_rows.iter().all(|row| matches!(row, Row::Rule)) {
        crate::table::separator_columns(lines[i]).unwrap_or(1)
    } else {
        1
    };
    let t = Table {
        indent: indent.into(),
        rows: table_rows,
        rule_columns,
        formulas,
    };
    let used = rows + t.formulas.len();
    (BlockKind::Table(t), used)
}

fn common_indent<'a>(lines: impl Iterator<Item = &'a str>) -> String {
    let mut common: Option<&str> = None;
    for l in lines {
        let (ind, _) = split_indent(l);
        common = Some(match common {
            None => ind,
            Some(c) => {
                let n = c
                    .bytes()
                    .zip(ind.bytes())
                    .take_while(|(a, b)| a == b)
                    .count();
                &c[..n]
            }
        });
    }
    common.unwrap_or("").to_owned()
}

fn join(first: &str, rest: &[&str], hang: &str) -> String {
    let mut text = first.to_owned();
    for l in rest {
        text.push('\n');
        text.push_str(&without_newline(l)[hang.len()..]);
    }
    text
}

fn text_lines(lines: &[&str], i: usize, open: &Containers) -> usize {
    let mut open = open.clone();
    open.enter(lines[i]);
    let mut n = i + 1;
    while n < lines.len()
        && (!starts_element(lines[n])
            || drawer_end(lines[n]) && drawer_close(lines, n, &open).is_none())
    {
        open.pass(lines[n]);
        n += 1;
    }
    n - i
}

fn list_item(
    lines: &[&str],
    i: usize,
    indent: &str,
    rest: &str,
    marker: crate::lines::Marker,
    open: &Containers,
) -> (BlockKind, usize) {
    let len = marker.len;
    let own = columns(indent);
    let cont = lines[i + 1..i + text_lines(lines, i, open)]
        .iter()
        .take_while(|l| columns(split_indent(l).0) > own)
        .count();
    let more = &lines[i + 1..i + 1 + cont];
    let hang = common_indent(more.iter().copied());
    let item = ListItem {
        indent: indent.into(),
        marker: rest[..len].into(),
        checkbox: marker.checkbox,
        text: crate::inline::parse(&join(&rest[len..], more, &hang)),
        continuation_indent: hang,
    };
    (BlockKind::ListItem(item), cont + 1)
}

fn footnote(lines: &[&str], i: usize, open: &Containers) -> Option<(BlockKind, usize)> {
    let line = without_newline(lines[i]);
    let label = footnote_label(line)?;
    let after = &line[4 + label.len() + 1..];
    let text = after.trim_start_matches([' ', '\t']);
    let n = text_lines(lines, i, open);
    let more = &lines[i + 1..i + n];
    let hang = common_indent(more.iter().copied());
    let f = Footnote {
        label: label.into(),
        gap: after[..after.len() - text.len()].into(),
        text: crate::inline::parse(&join(text, more, &hang)),
        continuation_indent: hang,
    };
    Some((BlockKind::Footnote(f), n))
}

fn paragraph(lines: &[&str], i: usize, open: &Containers) -> (BlockKind, usize) {
    let n = text_lines(lines, i, open);
    let all = &lines[i..i + n];
    let indent = common_indent(all.iter().copied());
    let first = &without_newline(all[0])[indent.len()..];
    let p = Paragraph {
        text: crate::inline::parse(&join(first, &all[1..], &indent)),
        indent,
    };
    (BlockKind::Paragraph(p), n)
}
