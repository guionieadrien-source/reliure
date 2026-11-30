//! Réécriture du titre et de l'auteur dans un ePub (métadonnées OPF uniquement).
//! L'original n'est jamais modifié : on écrit une copie corrigée.

use std::fs::File;
use std::io::{Read, Write};
use std::path::Path;
use zip::write::SimpleFileOptions;
use zip::{CompressionMethod, ZipArchive, ZipWriter};

fn esc(s: &str) -> String {
    s.replace('&', "&amp;").replace('<', "&lt;").replace('>', "&gt;")
}

fn attr(tag: &str, name: &str) -> Option<String> {
    let i = tag.find(&format!("{name}=\""))? + name.len() + 2;
    let j = tag[i..].find('"')?;
    Some(tag[i..i + j].to_string())
}

/// Chemin du fichier OPF d'après META-INF/container.xml.
fn opf_path(container: &str) -> Option<String> {
    let i = container.find("<rootfile ")?;
    let end = container[i..].find('>')? + i;
    attr(&container[i..end], "full-path")
}

/// Remplace le contenu du premier élément `<tag ...>...</tag>` ; renvoie None s'il n'existe pas.
fn replace_element(xml: &str, tag: &str, value: &str) -> Option<String> {
    let open = format!("<{tag}");
    let mut from = 0;
    while let Some(rel) = xml[from..].find(&open) {
        let s = from + rel;
        let after = xml[s + open.len()..].chars().next()?;
        if after == '>' || after.is_whitespace() || after == '/' {
            let gt = xml[s..].find('>')? + s;
            if xml[..gt].ends_with('/') {
                // élément vide <dc:title/> : on le transforme
                let head = &xml[s..gt - 1];
                return Some(format!("{}{head}>{}</{tag}>{}", &xml[..s], esc(value), &xml[gt + 1..]));
            }
            let close = format!("</{tag}>");
            let e = xml[gt..].find(&close)? + gt;
            return Some(format!("{}{}{}", &xml[..=gt], esc(value), &xml[e..]));
        }
        from = s + open.len();
    }
    None
}

pub fn patch_opf(opf: &str, title: Option<&str>, author: Option<&str>) -> String {
    let mut out = opf.to_string();
    if let Some(t) = title {
        if let Some(x) = replace_element(&out, "dc:title", t) {
            out = x;
        }
    }
    if let Some(a) = author {
        if let Some(x) = replace_element(&out, "dc:creator", a) {
            out = x;
        } else if let Some(i) = out.find("</metadata>") {
            out.insert_str(i, &format!("<dc:creator>{}</dc:creator>", esc(a)));
        }
    }
    out
}

/// Écrit dans `dst` une copie de `src` avec le titre/auteur corrigés.
pub fn rewrite(src: &Path, dst: &Path, title: Option<&str>, author: Option<&str>) -> Result<(), String> {
    let mut zin = ZipArchive::new(File::open(src).map_err(|e| e.to_string())?).map_err(|e| e.to_string())?;
    let mut container = String::new();
    zin.by_name("META-INF/container.xml")
        .map_err(|_| "ePub sans container.xml".to_string())?
        .read_to_string(&mut container)
        .map_err(|e| e.to_string())?;
    let opf_name = opf_path(&container).ok_or("OPF introuvable")?;
    let mut opf = String::new();
    zin.by_name(&opf_name)
        .map_err(|_| "OPF illisible".to_string())?
        .read_to_string(&mut opf)
        .map_err(|e| e.to_string())?;
    let new_opf = patch_opf(&opf, title, author);

    let mut zout = ZipWriter::new(File::create(dst).map_err(|e| e.to_string())?);
    for i in 0..zin.len() {
        let f = zin.by_index_raw(i).map_err(|e| e.to_string())?;
        if f.name() == opf_name {
            let opts = SimpleFileOptions::default().compression_method(CompressionMethod::Deflated);
            zout.start_file(opf_name.as_str(), opts).map_err(|e| e.to_string())?;
            zout.write_all(new_opf.as_bytes()).map_err(|e| e.to_string())?;
        } else {
            zout.raw_copy_file(f).map_err(|e| e.to_string())?;
        }
    }
    zout.finish().map_err(|e| e.to_string())?;
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    const OPF: &str = r#"<package><metadata xmlns:dc="x"><dc:title id="t">Vieux</dc:title><dc:creator opf:role="aut">Ancien</dc:creator></metadata></package>"#;

    #[test]
    fn remplace_titre_et_auteur() {
        let o = patch_opf(OPF, Some("Neuf & co"), Some("Moi"));
        assert!(o.contains(r#"<dc:title id="t">Neuf &amp; co</dc:title>"#));
        assert!(o.contains(r#"<dc:creator opf:role="aut">Moi</dc:creator>"#));
    }

    #[test]
    fn ajoute_auteur_absent() {
        let o = patch_opf("<metadata><dc:title>T</dc:title></metadata>", None, Some("Moi"));
        assert!(o.contains("<dc:creator>Moi</dc:creator></metadata>"));
        assert!(o.contains("<dc:title>T</dc:title>"));
    }

    #[test]
    fn epub_reecrit_reste_lisible() {
        let d = tempfile::tempdir().unwrap();
        let src = d.path().join("a.epub");
        let mut z = ZipWriter::new(File::create(&src).unwrap());
        let stored = SimpleFileOptions::default().compression_method(CompressionMethod::Stored);
        z.start_file("mimetype", stored).unwrap();
        z.write_all(b"application/epub+zip").unwrap();
        z.start_file("META-INF/container.xml", stored).unwrap();
        z.write_all(br#"<container><rootfiles><rootfile full-path="OEBPS/content.opf"/></rootfiles></container>"#).unwrap();
        z.start_file("OEBPS/content.opf", stored).unwrap();
        z.write_all(OPF.as_bytes()).unwrap();
        z.start_file("OEBPS/ch1.xhtml", stored).unwrap();
        z.write_all(b"chapitre").unwrap();
        z.finish().unwrap();
        let dst = d.path().join("b.epub");
        rewrite(&src, &dst, Some("Neuf"), Some("Moi")).unwrap();
        let mut a = ZipArchive::new(File::open(&dst).unwrap()).unwrap();
        let mut s = String::new();
        a.by_name("OEBPS/content.opf").unwrap().read_to_string(&mut s).unwrap();
        assert!(s.contains(">Neuf</dc:title>") && s.contains(">Moi</dc:creator>"));
        let mut c = String::new();
        a.by_name("OEBPS/ch1.xhtml").unwrap().read_to_string(&mut c).unwrap();
        assert_eq!(c, "chapitre");
        assert_eq!(a.by_index(0).unwrap().name(), "mimetype");
        // l'original est intact
        let mut o = ZipArchive::new(File::open(&src).unwrap()).unwrap();
        let mut so = String::new();
        o.by_name("OEBPS/content.opf").unwrap().read_to_string(&mut so).unwrap();
        assert!(so.contains("Vieux"));
    }
}
