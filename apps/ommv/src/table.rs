//! 표를 화면 너비에 맞춰 그린다.
//!
//! NSH `TextView` 의 표는 열마다 최소 너비(내용의 절반, 10~30rem)를 잡아서, 열이 많거나 글이 긴 표는 본문보다 넓어지고
//! 가로 스크롤바는 긴 표의 맨 아래에 숨는다(오른쪽이 잘린 것처럼 보인다). 그래서 열 너비를 내용 길이에 비례해 나눠
//! 본문 너비 안에 넣고, 긴 글은 칸 안에서 줄을 바꾼다. 열이 아주 많으면(13개 이상) 원래의 가로 스크롤 표를 쓴다.

use nsh_base::{
    text_view,
    text_view::{
        Block, ColumnAlign, Document, Inline, Table, TableCell, TextViewLinkPressEvent, TextViewPart, TextViewParts,
    },
    theme,
};
use nsh_core::prelude::*;

/// 이보다 열이 많으면 너비를 맞추지 않고 가로 스크롤 표를 쓴다.
const MAX_FIT_COLUMNS: usize = 12;

/// 글 한 줄의 너비 추정 (글자 크기 기준 em): 한글·한자 등은 1, 공백 0.3, 나머지 0.55.
fn width_of(line: &str) -> f32 {
    line.chars()
        .map(|c| match c as u32 {
            0x20 => 0.3,
            0x1100..=0x115f | 0x2e80..=0xa4cf | 0xac00..=0xd7a3 | 0xf900..=0xfaff | 0xff00..=0xff60 => 1.0,
            _ => 0.55,
        })
        .sum()
}

fn plain(content: &[Inline]) -> String {
    nsh_base::TextView::plain_text(Document::new(vec![Block::Paragraph {
        content: content.to_vec(),
    }]))
}

fn span(cell: &TableCell) -> usize {
    cell.colspan.map_or(1, |s| s.max(1) as usize)
}

/// 열마다 CSS grid 트랙: 짧은 열은 내용이 안 꺾이는 최소 너비를 주고, 남는 폭은 내용 길이(완만하게)에 비례해 나눈다.
/// 한 칸만 유난히 긴 열이 폭을 다 가져가지 않게, 평균 길이를 위주로 보고 가장 긴 칸은 조금만 반영한다.
fn tracks(table: &Table) -> String {
    let columns = table.columns();
    let mut lengths: Vec<Vec<f32>> = vec![Vec::new(); columns];
    for row in std::iter::once(&table.head).chain(&table.rows) {
        let mut c = 0;
        for cell in row {
            if c >= columns {
                break;
            }
            if span(cell) == 1 {
                let w = plain(&cell.content).lines().map(width_of).fold(0.0, f32::max);
                lengths[c].push(w.min(120.0));
            }
            c += span(cell);
        }
    }
    lengths
        .iter()
        .map(|w| {
            let longest = w.iter().copied().fold(0.0, f32::max);
            let average = w.iter().sum::<f32>() / w.len().max(1) as f32;
            let weight = (0.7 * average + 0.3 * longest).clamp(2.0, 120.0).powf(0.7);
            // 1rem = 16pt, 표 글자는 14pt. 칸 안여백(좌우 10pt)까지
            let min = if longest <= 8.0 { longest * 0.875 + 1.5 } else { 5.0 };
            format!("minmax({min:.2}rem, {weight:.2}fr)")
        })
        .collect::<Vec<_>>()
        .join(" ")
}

/// 표 `table` 을 그린다. `on_link` 은 칸 안 링크, `math` 는 칸 안 수식.
pub fn render(
    table: Table,
    scale: f32,
    on_link: impl Fn(&str) + Clone + 'static,
    math: impl Fn(&nsh_base::text_view::TextViewMath) -> AnyElement + Clone + 'static,
) -> AnyElement {
    let columns = table.columns();
    if columns == 0 {
        return view().into_element();
    }
    if columns > MAX_FIT_COLUMNS {
        return text_view()
            .document(Document::new(vec![Block::Table(table)]))
            .render_math(move |m| math(m))
            .on_link_press(move |e: &TextViewLinkPressEvent| on_link(&e.url))
            .into_element();
    }
    provide_context(TextViewParts::new().part(TextViewPart::Root, move |s| s.text_size(px(14.0 * scale))));

    let tracks = tracks(&table);
    let mut cells = Vec::new();
    for (r, row) in std::iter::once(&table.head).chain(&table.rows).enumerate() {
        let head = r == 0;
        let line = i16::try_from(r + 1).unwrap_or(i16::MAX);
        let mut c = 0;
        let mut placed: Vec<(usize, usize, Vec<Inline>)> = Vec::new();
        for cell in row {
            if c >= columns {
                break;
            }
            let n = span(cell).min(columns - c);
            placed.push((c, n, cell.content.clone()));
            c += n;
        }
        placed.extend((c..columns).map(|c| (c, 1, Vec::new())));
        for (c, n, content) in placed {
            let align = table.align.get(c).copied().unwrap_or_default();
            let (link, math) = (on_link.clone(), math.clone());
            let body = text_view()
                .document(Document::new(vec![Block::Paragraph { content }]))
                .render_math(move |m| math(m))
                .on_link_press(move |e: &TextViewLinkPressEvent| link(&e.url));
            let mut cell = view()
                .row_start(line)
                .col_start(i16::try_from(c + 1).unwrap_or(i16::MAX))
                .col_end(i16::try_from(c + 1 + n).unwrap_or(i16::MAX))
                .min_w(px(0.0))
                .px(px(10.0))
                .py(px(7.0))
                .border_r_1()
                .border_b_1()
                .border_color(move || theme().border);
            cell = match align {
                ColumnAlign::Center => cell.items_center(),
                ColumnAlign::Right => cell.items_end(),
                _ => cell,
            };
            if head {
                cell = cell.bg(move || theme().muted).font_weight(FontWeight::SEMIBOLD);
            }
            cells.push(cell.child(body).into_element());
        }
    }
    view()
        .grid()
        .grid_template_columns(SharedString::from(tracks))
        .w_full()
        .border_t_1()
        .border_l_1()
        .border_color(move || theme().border)
        .children(cells)
        .into_element()
}

#[cfg(test)]
mod tests {
    use super::*;

    fn table(rows: &[&[&str]]) -> Table {
        let md = rows
            .iter()
            .enumerate()
            .map(|(i, r)| {
                let line = format!("| {} |", r.join(" | "));
                if i == 0 {
                    format!("{line}\n|{}", "---|".repeat(r.len()))
                } else {
                    line
                }
            })
            .collect::<Vec<_>>()
            .join("\n");
        match nsh_base::TextView::parse(md, None, None).blocks.into_iter().next() {
            Some(Block::Table(t)) => t,
            other => panic!("not a table: {other:?}"),
        }
    }

    #[test]
    fn long_columns_get_more_room_and_short_ones_keep_their_width() {
        let t = table(&[
            &["ID", "설명"],
            &[
                "FE-1",
                "그래프와 색상 중심으로 보여 주는 결과 화면을 만든다 그리고 상세 해설은 골라 본다",
            ],
        ]);
        let tracks = tracks(&t);
        let parts: Vec<&str> = tracks.split(") ").collect();
        assert_eq!(parts.len(), 2);
        let weight = |p: &str| -> f32 {
            p.split(", ")
                .nth(1)
                .unwrap()
                .trim_end_matches(')')
                .trim_end_matches("fr")
                .parse()
                .unwrap()
        };
        assert!(weight(parts[1]) > weight(parts[0]) * 3.0, "{tracks}");
        assert!(parts[0].starts_with("minmax(3."), "{tracks}");
        assert!(parts[1].starts_with("minmax(5.00rem"), "{tracks}");
    }
}
