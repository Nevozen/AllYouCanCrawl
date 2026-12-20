//! A deliberately small field grammar, not an interpreter for page content.

use aycc_engine::web::Failure;
use serde_json::Value;

fn canonical(word: &str) -> Option<&'static str> {
    Some(match word {
        "name" | "nama" | "names" => "name",
        "price" | "harga" | "prices" => "price",
        "stock" | "stok" | "inventory" | "persediaan" => "stock",
        "availability" | "available" | "ketersediaan" => "available",
        "image" | "gambar" | "foto" | "photo" => "image",
        "link" | "url" | "tautan" => "url",
        "title" | "judul" | "titles" => "title",
        "author" | "penulis" | "authors" => "author",
        "date" | "tanggal" | "dates" => "date",
        "description" | "deskripsi" => "description",
        "content" | "isi" | "konten" => "content",
        "text" | "teks" => "text",
        "language" | "bahasa" => "language",
        "id" => "id",
        "sku" => "sku",
        _ => return None,
    })
}

pub(super) fn fields(prompt: &str) -> Result<Vec<String>, Failure> {
    let unsupported = Failure::Invalid("unsupported prompt; use explicit --fields or selectors");
    if prompt.len() > 512 {
        return Err(unsupported);
    }
    let prompt = prompt.to_lowercase();
    let mut words = prompt
        .split(|c: char| c.is_whitespace() || ",.;&?".contains(c))
        .filter(|s| !s.is_empty())
        .peekable();
    let mut fields = Vec::new();
    while let Some(word) = words.next() {
        if matches!(
            word,
            "ambil"
                | "ambilkan"
                | "tolong"
                | "tampilkan"
                | "semua"
                | "dari"
                | "dan"
                | "serta"
                | "untuk"
                | "setiap"
                | "produk"
                | "artikel"
                | "berita"
                | "data"
                | "please"
                | "get"
                | "extract"
                | "show"
                | "all"
                | "from"
                | "each"
                | "and"
                | "for"
                | "the"
                | "of"
                | "product"
                | "products"
                | "article"
                | "articles"
                | "news"
        ) {
            continue;
        }
        if word == "ketersediaan" && words.peek() == Some(&"stok") {
            continue;
        }
        let name = canonical(word).ok_or(unsupported)?;
        if !fields.iter().any(|field| field == name) {
            fields.push(name.to_owned());
        }
    }
    if fields.is_empty() {
        Err(unsupported)
    } else {
        Ok(fields)
    }
}

/// Prefer an exact key. If only a translated or nested key exists, require
/// one unambiguous match; never align independent arrays by position.
pub(super) fn lookup<'a>(row: &'a Value, field: &str) -> Result<Option<&'a Value>, Failure> {
    if let Some(value) = row.get(field) {
        return Ok(Some(value));
    }
    let mut pending = vec![row];
    let mut found = None;
    while let Some(value) = pending.pop() {
        if let Some(object) = value.as_object() {
            for (key, child) in object {
                if canonical(&key.to_ascii_lowercase()) == Some(field) {
                    if found.is_some() {
                        return Err(Failure::Invalid("ambiguous prompt field; use --fields"));
                    }
                    found = Some(child);
                } else if child.is_object() {
                    pending.push(child);
                }
            }
        }
    }
    Ok(found)
}
