use std::path::Path;

use leptos::prelude::*;

use crate::common::icons::{
    DocumentIcon, FileCertificateIcon, FileCodeIcon, FileExcelIcon, FileIcon, FilePdfIcon, FileWordIcon,
    FileZipperIcon, HtmlFileIcon, IconColor, ImageIcon,
};

/// File kind determined by the file extension.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum FileKind {
    Pdf,
    Word,
    Image,
    Sheet,
    /// Plain text files.
    Text,
    /// Source code files.
    Code,
    Html,
    Archive,
    /// SSL/TLS certificates and certificate requests.
    Certificate,
    /// All other files.
    Other,
}

impl FileKind {
    /// Determines the file kind by the file name.
    ///
    /// The extension case is ignored.
    pub fn from_name(name: &str) -> Self {
        let Some(extension) = Path::new(name).extension().and_then(|extension| extension.to_str()) else {
            return Self::Other;
        };

        match extension.to_ascii_lowercase().as_str() {
            "pdf" => Self::Pdf,
            "doc" | "docx" | "docm" | "dot" | "dotx" | "odt" | "rtf" => Self::Word,
            "png" | "jpg" | "jpeg" | "jfif" | "gif" | "bmp" | "webp" | "svg" | "ico" | "avif" | "tif" | "tiff"
            | "heic" | "heif" => Self::Image,
            "xls" | "xlsx" | "xlsm" | "xlsb" | "xlt" | "xltx" | "ods" | "csv" | "tsv" | "numbers" => Self::Sheet,
            "txt" | "text" | "md" | "markdown" | "log" | "rst" | "adoc" | "org" | "tex" => Self::Text,
            "html" | "htm" | "xhtml" => Self::Html,
            "zip" | "tar" | "7z" | "gz" | "tgz" | "bz2" | "xz" | "zst" | "rar" => Self::Archive,
            "rs" | "js" | "mjs" | "cjs" | "jsx" | "ts" | "tsx" | "vue" | "svelte" | "c" | "h" | "cc" | "cpp"
            | "cxx" | "hpp" | "hxx" | "cs" | "java" | "kt" | "kts" | "scala" | "groovy" | "go" | "py" | "rb"
            | "php" | "pl" | "lua" | "swift" | "m" | "mm" | "dart" | "zig" | "nim" | "hs" | "ml" | "ex" | "exs"
            | "erl" | "clj" | "r" | "jl" | "sql" | "sh" | "bash" | "zsh" | "fish" | "ps1" | "bat" | "cmd" | "asm"
            | "s" | "wasm" | "wat" | "css" | "scss" | "sass" | "less" | "json" | "yaml" | "yml" | "toml" | "xml"
            | "ini" | "cfg" | "conf" | "proto" | "graphql" | "nix" | "cmake" | "gradle" | "diff" | "patch"
            | "ipynb" => Self::Code,
            "cer" | "crt" | "cert" | "der" | "pem" | "csr" | "p7b" | "p7c" | "p12" | "pfx" => Self::Certificate,
            _ => Self::Other,
        }
    }
}

/// Icon of the file kind.
#[component]
pub fn FileKindIcon(
    kind: FileKind,
    #[prop(optional)] color: IconColor,
    #[prop(optional, into)] class: String,
) -> impl IntoView {
    match kind {
        FileKind::Pdf => view! { <FilePdfIcon color class /> }.into_any(),
        FileKind::Word => view! { <FileWordIcon color class /> }.into_any(),
        FileKind::Image => view! { <ImageIcon color class /> }.into_any(),
        FileKind::Sheet => view! { <FileExcelIcon color class /> }.into_any(),
        FileKind::Text => view! { <DocumentIcon color class /> }.into_any(),
        FileKind::Code => view! { <FileCodeIcon color class /> }.into_any(),
        FileKind::Html => view! { <HtmlFileIcon color class /> }.into_any(),
        FileKind::Archive => view! { <FileZipperIcon color class /> }.into_any(),
        FileKind::Certificate => view! { <FileCertificateIcon color class /> }.into_any(),
        FileKind::Other => view! { <FileIcon color class /> }.into_any(),
    }
}

#[cfg(test)]
mod tests {
    use super::FileKind;

    #[test]
    fn file_kind_is_determined_by_extension() {
        for (name, expected) in [
            ("report.pdf", FileKind::Pdf),
            ("letter.doc", FileKind::Word),
            ("letter.docx", FileKind::Word),
            ("photo.png", FileKind::Image),
            ("photo.JPEG", FileKind::Image),
            ("table.xlsx", FileKind::Sheet),
            ("table.csv", FileKind::Sheet),
            ("notes.txt", FileKind::Text),
            ("README.md", FileKind::Text),
            ("main.rs", FileKind::Code),
            ("index.js", FileKind::Code),
            ("main.cpp", FileKind::Code),
            ("main.c", FileKind::Code),
            ("Main.java", FileKind::Code),
            ("index.html", FileKind::Html),
            ("backup.zip", FileKind::Archive),
            ("backup.tar", FileKind::Archive),
            ("backup.tar.gz", FileKind::Archive),
            ("backup.7z", FileKind::Archive),
            ("server.cer", FileKind::Certificate),
            ("server.crt", FileKind::Certificate),
            ("chain.PEM", FileKind::Certificate),
            ("identity.pfx", FileKind::Certificate),
            ("нотатки.txt", FileKind::Text),
        ] {
            assert_eq!(FileKind::from_name(name), expected, "{name}");
        }
    }

    #[test]
    fn unknown_files_have_other_kind() {
        for name in ["", "Makefile", ".gitignore", ".png", "file.", "file.unknown", "png"] {
            assert_eq!(FileKind::from_name(name), FileKind::Other, "{name}");
        }
    }
}
