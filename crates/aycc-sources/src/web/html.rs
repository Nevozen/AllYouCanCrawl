use aycc_engine::web::{Failure, Frontier, nofollow, target};
use parsec::{Document, Kind, NodeId, css::SelectorList};
use serde_json::json;
use url::Url;

use super::{Pagination, Record, public_url};

pub(super) fn select(doc: &Document, css: &str) -> Result<Vec<NodeId>, Failure> {
    Ok(SelectorList::parse(css)
        .map_err(|_| Failure::Invalid("invalid CSS selector"))?
        .select(doc, doc.root()))
}

pub(super) fn attr<'a>(doc: &'a Document, node: NodeId, key: &str) -> Option<&'a str> {
    doc.attrs(node)
        .find(|(_, name, _)| *name == key)
        .map(|(_, _, value)| value)
}

pub(super) fn text(doc: &Document, node: NodeId) -> String {
    let mut result = String::new();
    let mut stack = vec![node];
    while let Some(n) = stack.pop() {
        if let Kind::Text(raw) = doc.kind(n) {
            for word in raw.split_whitespace() {
                if !result.is_empty() {
                    result.push(' ');
                }
                result.push_str(word);
            }
        }
        let from = stack.len();
        stack.extend(doc.children(n));
        stack[from..].reverse();
    }
    result
}

pub(super) fn parse(source: &str) -> Result<Document, Failure> {
    let mut doc = parsec::parse(source, false);
    if doc.len() > 100_000 {
        return Err(Failure::Invalid("HTML node limit exceeded"));
    }
    for node in select(
        &doc,
        "script,style,template,noscript,[hidden],[aria-hidden='true']",
    )? {
        doc.remove(node);
    }
    Ok(doc)
}

pub(super) fn base(doc: &Document, url: &Url) -> Result<Url, Failure> {
    Ok(select(doc, "base[href]")?
        .first()
        .and_then(|&n| attr(doc, n, "href"))
        .and_then(|href| url.join(href).ok())
        .unwrap_or_else(|| url.clone()))
}

pub(super) fn overview(doc: &Document, url: &Url) -> Result<Record, Failure> {
    let mut result = Record::new();
    let title = select(doc, "title")?.first().map(|&n| text(doc, n));
    let description = select(doc, "meta[name='description']")?
        .first()
        .and_then(|&n| attr(doc, n, "content"));
    let language = select(doc, "html")?
        .first()
        .and_then(|&n| attr(doc, n, "lang"));
    let body = select(doc, "body")?.first().map(|&n| text(doc, n));
    let base = base(doc, url)?;
    let images = select(doc, "img[src]")?
        .into_iter()
        .filter_map(|node| {
            let src = base.join(attr(doc, node, "src")?).ok()?;
            let src = target(src.as_str()).ok()?;
            Some(json!({"src": public_url(&src), "alt": attr(doc, node, "alt")}))
        })
        .collect::<Vec<_>>();
    let rows = SelectorList::parse(":scope > tr, :scope > :is(thead,tbody,tfoot) > tr")
        .map_err(|_| Failure::Invalid("invalid table selector"))?;
    let mut tables = Vec::new();
    for table in select(doc, "table")? {
        let mut grid = Vec::new();
        for row in rows.select(doc, table) {
            let cells = doc
                .children(row)
                .filter(|&node| matches!(doc.lower_name(node), Some("td" | "th")))
                .map(|node| text(doc, node))
                .collect::<Vec<_>>();
            grid.push(cells);
        }
        tables.push(grid);
    }
    result.insert("title".into(), json!(title));
    result.insert("description".into(), json!(description));
    result.insert("language".into(), json!(language));
    result.insert("text".into(), json!(body));
    result.insert("images".into(), json!(images));
    result.insert("tables".into(), json!(tables));
    Ok(result)
}

pub(super) fn discover(
    doc: &Document,
    url: &Url,
    queue: &mut Frontier,
    depth: u32,
    pagination: &Pagination,
) -> Result<(), Failure> {
    for node in select(doc, "meta[name][content]")? {
        if attr(doc, node, "name").is_some_and(|name| {
            name.eq_ignore_ascii_case("robots") || name.eq_ignore_ascii_case("AllYouCanCrawl")
        }) && attr(doc, node, "content").is_some_and(nofollow)
        {
            return if pagination.explicit() {
                Err(Failure::Disallowed)
            } else {
                Ok(())
            };
        }
    }
    let base = base(doc, url)?;
    match pagination {
        Pagination::Next(css) => {
            let mut links = css.select_iter(doc, doc.root());
            let Some(link) = links.next() else {
                return Ok(());
            };
            if links.next().is_some() {
                return Err(Failure::Invalid("ambiguous next link"));
            }
            if attr(doc, link, "rel").is_some_and(nofollow) || attr(doc, link, "download").is_some()
            {
                return Err(Failure::Disallowed);
            }
            let href = attr(doc, link, "href")
                .filter(|s| s.len() <= 4096 && !s.trim().is_empty())
                .ok_or(Failure::Invalid("missing or invalid next link"))?;
            let next = base
                .join(href)
                .map_err(|_| Failure::Invalid("invalid next link"))?;
            return queue.paginate(&next, depth);
        }
        Pagination::Json { .. } => return Err(Failure::Invalid("expected JSON pagination")),
        Pagination::Links => {}
    }
    for link in select(doc, "a[href]:not([download]),area[href]")? {
        if !attr(doc, link, "rel").is_some_and(nofollow)
            && let Some(href) = attr(doc, link, "href")
        {
            queue.discover(&base, href, depth);
        }
    }
    Ok(())
}
