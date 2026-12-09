use std::io;

use quick_xml::Writer;
use quick_xml::events::{BytesDecl, BytesEnd, BytesStart, BytesText, Event};

pub const OPDS_NAVIGATION_MIME: &str =
    "application/atom+xml;profile=opds-catalog;kind=navigation;charset=utf-8";
pub const OPDS_ACQUISITION_MIME: &str =
    "application/atom+xml;profile=opds-catalog;kind=acquisition;charset=utf-8";
pub const OPDS_NAVIGATION_LINK_TYPE: &str =
    "application/atom+xml;profile=opds-catalog;kind=navigation";
pub const OPDS_ACQUISITION_LINK_TYPE: &str =
    "application/atom+xml;profile=opds-catalog;kind=acquisition";
pub const OPENSEARCH_MIME: &str = "application/opensearchdescription+xml; charset=utf-8";
pub const OPENSEARCH_LINK_TYPE: &str = "application/opensearchdescription+xml";
pub const CBZ_MIME: &str = "application/vnd.comicbook+zip";

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum OpdsFeedKind {
    Navigation,
    Acquisition,
}

impl OpdsFeedKind {
    pub fn content_type(self) -> &'static str {
        match self {
            Self::Navigation => OPDS_NAVIGATION_MIME,
            Self::Acquisition => OPDS_ACQUISITION_MIME,
        }
    }

    pub fn link_type(self) -> &'static str {
        match self {
            Self::Navigation => OPDS_NAVIGATION_LINK_TYPE,
            Self::Acquisition => OPDS_ACQUISITION_LINK_TYPE,
        }
    }
}

#[derive(Debug, Clone)]
pub struct OpdsPagination {
    pub page: usize,
    pub per_page: usize,
    pub total_items: usize,
    pub base_path: String,
    pub extra_query: Option<String>,
}

impl OpdsPagination {
    pub fn total_pages(&self) -> usize {
        if self.total_items == 0 || self.per_page == 0 {
            1
        } else {
            self.total_items.div_ceil(self.per_page)
        }
    }

    pub fn clamped_page(&self) -> usize {
        self.page.clamp(1, self.total_pages())
    }

    pub fn start_index(&self) -> usize {
        if self.total_items == 0 {
            0
        } else {
            (self.clamped_page() - 1) * self.per_page + 1
        }
    }

    pub fn page_href(&self, page: usize) -> String {
        let mut params = Vec::new();
        if let Some(extra) = self
            .extra_query
            .as_deref()
            .filter(|query| !query.is_empty())
        {
            params.push(extra.to_owned());
        }
        if page > 1 {
            params.push(format!("page={page}"));
        }

        if params.is_empty() {
            self.base_path.clone()
        } else {
            format!("{}?{}", self.base_path, params.join("&"))
        }
    }
}

#[derive(Debug, Clone)]
pub struct OpdsFeedMeta<'a> {
    pub id: &'a str,
    pub title: &'a str,
    pub updated: &'a str,
    pub self_href: &'a str,
    pub up_href: Option<&'a str>,
    pub include_search: bool,
    pub pagination: Option<&'a OpdsPagination>,
}

#[derive(Debug, Clone)]
pub struct OpdsNavigationEntry {
    pub id: String,
    pub title: String,
    pub updated: String,
    pub content: String,
    pub author: Option<String>,
    pub categories: Vec<String>,
    pub href: String,
    pub target_kind: OpdsFeedKind,
    pub cover_href: Option<String>,
}

#[derive(Debug, Clone)]
pub struct OpdsAcquisitionEntry {
    pub id: String,
    pub title: String,
    pub updated: String,
    pub summary: Option<String>,
    pub author: Option<String>,
    pub language: Option<String>,
    pub acquisition_href: String,
    pub file_size_bytes: Option<i64>,
    pub cover_href: Option<String>,
}

pub fn render_opensearch_description() -> Result<String, io::Error> {
    let mut writer = Writer::new_with_indent(Vec::new(), b' ', 2);
    writer.write_event(Event::Decl(BytesDecl::new("1.0", Some("utf-8"), None)))?;

    let mut root = BytesStart::new("OpenSearchDescription");
    root.push_attribute(("xmlns", "http://a9.com/-/spec/opensearch/1.1/"));
    writer.write_event(Event::Start(root))?;

    write_text(&mut writer, "ShortName", "MangaHub")?;
    write_text(
        &mut writer,
        "Description",
        "Buscar mangás na sua biblioteca do MangaHub",
    )?;
    write_text(&mut writer, "InputEncoding", "UTF-8")?;
    write_text(&mut writer, "OutputEncoding", "UTF-8")?;

    let mut url = BytesStart::new("Url");
    url.push_attribute(("type", OPDS_NAVIGATION_LINK_TYPE));
    url.push_attribute(("template", "/opds/search?q={searchTerms}"));
    writer.write_event(Event::Empty(url))?;

    writer.write_event(Event::End(BytesEnd::new("OpenSearchDescription")))?;

    String::from_utf8(writer.into_inner())
        .map_err(|error| io::Error::new(io::ErrorKind::InvalidData, error))
}

pub fn render_navigation_feed(
    meta: &OpdsFeedMeta<'_>,
    entries: &[OpdsNavigationEntry],
) -> Result<String, io::Error> {
    let mut writer = start_feed(meta, OpdsFeedKind::Navigation)?;

    for entry in entries {
        writer.write_event(Event::Start(BytesStart::new("entry")))?;
        write_text(&mut writer, "id", &entry.id)?;
        write_text(&mut writer, "title", &entry.title)?;
        write_text(&mut writer, "updated", &entry.updated)?;

        if let Some(author) = non_empty(entry.author.as_deref()) {
            write_author(&mut writer, author)?;
        }

        for category in &entry.categories {
            if let Some(term) = non_empty(Some(category.as_str())) {
                let mut cat = BytesStart::new("category");
                cat.push_attribute(("term", term));
                cat.push_attribute(("label", term));
                writer.write_event(Event::Empty(cat))?;
            }
        }

        let mut content_el = BytesStart::new("content");
        content_el.push_attribute(("type", "text"));
        writer.write_event(Event::Start(content_el))?;
        writer.write_event(Event::Text(BytesText::new(&entry.content)))?;
        writer.write_event(Event::End(BytesEnd::new("content")))?;

        if let Some(cover_href) = entry.cover_href.as_deref() {
            write_cover_links(&mut writer, cover_href)?;
        }

        let mut link = BytesStart::new("link");
        link.push_attribute(("rel", "subsection"));
        link.push_attribute(("href", entry.href.as_str()));
        link.push_attribute(("type", entry.target_kind.link_type()));
        writer.write_event(Event::Empty(link))?;

        writer.write_event(Event::End(BytesEnd::new("entry")))?;
    }

    finish_feed(writer)
}

pub fn render_acquisition_feed(
    meta: &OpdsFeedMeta<'_>,
    entries: &[OpdsAcquisitionEntry],
) -> Result<String, io::Error> {
    let mut writer = start_feed(meta, OpdsFeedKind::Acquisition)?;

    for entry in entries {
        writer.write_event(Event::Start(BytesStart::new("entry")))?;
        write_text(&mut writer, "id", &entry.id)?;
        write_text(&mut writer, "title", &entry.title)?;
        write_text(&mut writer, "updated", &entry.updated)?;

        if let Some(author) = non_empty(entry.author.as_deref()) {
            write_author(&mut writer, author)?;
        }

        if let Some(language) = non_empty(entry.language.as_deref()) {
            write_text(&mut writer, "dc:language", language)?;
        }

        if let Some(summary) = non_empty(entry.summary.as_deref()) {
            let mut summary_el = BytesStart::new("summary");
            summary_el.push_attribute(("type", "text"));
            writer.write_event(Event::Start(summary_el))?;
            writer.write_event(Event::Text(BytesText::new(summary)))?;
            writer.write_event(Event::End(BytesEnd::new("summary")))?;
        }

        if let Some(cover_href) = entry.cover_href.as_deref() {
            write_cover_links(&mut writer, cover_href)?;
        }

        let mut acq = BytesStart::new("link");
        acq.push_attribute(("rel", "http://opds-spec.org/acquisition"));
        acq.push_attribute(("href", entry.acquisition_href.as_str()));
        acq.push_attribute(("type", CBZ_MIME));
        let size_str = entry
            .file_size_bytes
            .filter(|&size| size > 0)
            .map(|size| size.to_string());
        if let Some(length) = size_str.as_deref() {
            acq.push_attribute(("length", length));
        }
        writer.write_event(Event::Empty(acq))?;

        writer.write_event(Event::End(BytesEnd::new("entry")))?;
    }

    finish_feed(writer)
}

fn start_feed(meta: &OpdsFeedMeta<'_>, kind: OpdsFeedKind) -> Result<Writer<Vec<u8>>, io::Error> {
    let mut writer = Writer::new_with_indent(Vec::new(), b' ', 2);
    writer.write_event(Event::Decl(BytesDecl::new("1.0", Some("utf-8"), None)))?;

    let mut feed = BytesStart::new("feed");
    feed.push_attribute(("xmlns", "http://www.w3.org/2005/Atom"));
    feed.push_attribute(("xmlns:opds", "http://opds-spec.org/2010/catalog"));
    feed.push_attribute(("xmlns:dc", "http://purl.org/dc/terms/"));
    feed.push_attribute(("xmlns:opensearch", "http://a9.com/-/spec/opensearch/1.1/"));
    writer.write_event(Event::Start(feed))?;

    write_text(&mut writer, "id", meta.id)?;
    write_text(&mut writer, "title", meta.title)?;
    write_text(&mut writer, "updated", meta.updated)?;
    write_author(&mut writer, "MangaHub")?;

    let mut self_link = BytesStart::new("link");
    self_link.push_attribute(("rel", "self"));
    self_link.push_attribute(("href", meta.self_href));
    self_link.push_attribute(("type", kind.link_type()));
    writer.write_event(Event::Empty(self_link))?;

    let mut start_link = BytesStart::new("link");
    start_link.push_attribute(("rel", "start"));
    start_link.push_attribute(("href", "/opds"));
    start_link.push_attribute(("type", OPDS_NAVIGATION_LINK_TYPE));
    writer.write_event(Event::Empty(start_link))?;

    if let Some(up) = meta.up_href {
        let mut up_link = BytesStart::new("link");
        up_link.push_attribute(("rel", "up"));
        up_link.push_attribute(("href", up));
        up_link.push_attribute(("type", OPDS_NAVIGATION_LINK_TYPE));
        writer.write_event(Event::Empty(up_link))?;
    }

    if meta.include_search {
        let mut search_link = BytesStart::new("link");
        search_link.push_attribute(("rel", "search"));
        search_link.push_attribute(("href", "/opds/opensearch.xml"));
        search_link.push_attribute(("type", OPENSEARCH_LINK_TYPE));
        search_link.push_attribute(("title", "Buscar na biblioteca"));
        writer.write_event(Event::Empty(search_link))?;
    }

    if let Some(pagination) = meta.pagination {
        let current = pagination.clamped_page();
        let total_pages = pagination.total_pages();

        write_text(
            &mut writer,
            "opensearch:totalResults",
            &pagination.total_items.to_string(),
        )?;
        write_text(
            &mut writer,
            "opensearch:itemsPerPage",
            &pagination.per_page.to_string(),
        )?;
        write_text(
            &mut writer,
            "opensearch:startIndex",
            &pagination.start_index().to_string(),
        )?;

        if total_pages > 1 {
            write_nav_link(&mut writer, "first", &pagination.page_href(1), kind)?;
        }
        if current > 1 {
            write_nav_link(
                &mut writer,
                "previous",
                &pagination.page_href(current - 1),
                kind,
            )?;
        }
        if current < total_pages {
            write_nav_link(
                &mut writer,
                "next",
                &pagination.page_href(current + 1),
                kind,
            )?;
        }
        if total_pages > 1 {
            write_nav_link(
                &mut writer,
                "last",
                &pagination.page_href(total_pages),
                kind,
            )?;
        }
    }

    Ok(writer)
}

fn finish_feed(mut writer: Writer<Vec<u8>>) -> Result<String, io::Error> {
    writer.write_event(Event::End(BytesEnd::new("feed")))?;
    String::from_utf8(writer.into_inner())
        .map_err(|error| io::Error::new(io::ErrorKind::InvalidData, error))
}

fn write_nav_link(
    writer: &mut Writer<Vec<u8>>,
    rel: &str,
    href: &str,
    kind: OpdsFeedKind,
) -> Result<(), io::Error> {
    let mut link = BytesStart::new("link");
    link.push_attribute(("rel", rel));
    link.push_attribute(("href", href));
    link.push_attribute(("type", kind.link_type()));
    writer.write_event(Event::Empty(link))?;
    Ok(())
}

fn write_author(writer: &mut Writer<Vec<u8>>, name: &str) -> Result<(), io::Error> {
    writer.write_event(Event::Start(BytesStart::new("author")))?;
    write_text(writer, "name", name)?;
    writer.write_event(Event::End(BytesEnd::new("author")))?;
    Ok(())
}

fn write_cover_links(writer: &mut Writer<Vec<u8>>, cover_href: &str) -> Result<(), io::Error> {
    for rel in [
        "http://opds-spec.org/image",
        "http://opds-spec.org/image/thumbnail",
    ] {
        let mut link = BytesStart::new("link");
        link.push_attribute(("rel", rel));
        link.push_attribute(("href", cover_href));
        link.push_attribute(("type", "image/jpeg"));
        writer.write_event(Event::Empty(link))?;
    }
    Ok(())
}

fn write_text(writer: &mut Writer<Vec<u8>>, tag: &str, value: &str) -> Result<(), io::Error> {
    writer.write_event(Event::Start(BytesStart::new(tag)))?;
    writer.write_event(Event::Text(BytesText::new(value)))?;
    writer.write_event(Event::End(BytesEnd::new(tag)))?;
    Ok(())
}

fn non_empty(value: Option<&str>) -> Option<&str> {
    value.map(str::trim).filter(|text| !text.is_empty())
}
