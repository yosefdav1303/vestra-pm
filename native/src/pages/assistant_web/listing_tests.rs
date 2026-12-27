use super::*;

fn page(url: &str, html: &str) -> Option<Listing> {
    read(&Url::parse(url).unwrap(), html, false)
}

const DATA: &str = r#"<html><head><title>BA-104</title><script type="application/ld+json">
{"@context":"https://schema.org","@graph":[{"@type":"WebSite","name":"x"},{"@type":"JobPosting","title":"Treasury Business Analyst",
"identifier":{"@type":"PropertyValue","name":"Bank Contoh","value":"BA-104"},"datePosted":"2026-12-29T08:00:00+07:00","validThrough":"2099-01-05",
"employmentType":["FULL_TIME","CONTRACTOR"],"hiringOrganization":{"@type":"Organization","name":"PT Bank Contoh &amp; Rekan"},
"jobLocation":[{"@type":"Place","address":{"@type":"PostalAddress","addressLocality":"Jakarta Selatan","addressRegion":"DKI Jakarta","addressCountry":{"@type":"Country","name":"ID"}}}],
"description":"&lt;p&gt;Tim treasury.&lt;/p&gt;&lt;h3&gt;Kualifikasi&lt;/h3&gt;&lt;ul&gt;&lt;li&gt;Pengalaman UAT dan settlement FX di OPICS&lt;/li&gt;&lt;li&gt;Paham SQL dan alur treasury&lt;/li&gt;&lt;/ul&gt;&lt;h3&gt;Benefit&lt;/h3&gt;&lt;p&gt;Asuransi untuk keluarga&lt;/p&gt;"}]}
</script></head><body><h1>Treasury Business Analyst</h1><p>Lamar sekarang</p></body></html>"#;

#[test]
fn the_data_a_site_adds_for_search_engines_is_read_as_it_stands() {
    let job = page("https://karier.bankcontoh.example/ba-104", DATA).unwrap();
    assert_eq!((job.title.as_str(), job.org.as_str()), ("Treasury Business Analyst", "PT Bank Contoh & Rekan"));
    assert_eq!((job.place.as_str(), job.country.as_str()), ("Jakarta Selatan, DKI Jakarta", "ID"));
    assert_eq!((job.ids, job.contract.as_str()), (vec!["BA-104".to_owned()], "Full-time, Contract"));
    assert_eq!((job.published.as_deref(), job.closes.as_deref()), (Some("2026-12-29"), Some("2099-01-05")));
    assert_eq!(job.needs, ["Pengalaman UAT dan settlement FX di OPICS", "Paham SQL dan alur treasury"]);
    assert!(job.official && job.shut.is_none());
}

#[test]
fn only_words_on_the_page_close_an_opening() {
    let with = |words: &str| page("https://a.example/1", &DATA.replace("Lamar sekarang", words)).unwrap().shut;
    assert_eq!(with("Lowongan ini sudah ditutup.").as_deref(), Some("Lowongan ini sudah ditutup."));
    assert_eq!(with("We are no longer accepting applications for this role.").is_some(), true);
    assert_eq!(with("Lowongan ditutup pada 5 Januari 2099."), None, "that is when it will close");
    assert_eq!(with("Masuk untuk melamar"), None);
    let past = page("https://a.example/1", &DATA.replace("2099-01-05", "2026-01-05")).unwrap();
    assert!(past.shut.unwrap().contains("2026-01-05"));
}

#[test]
fn a_page_without_such_data_counts_only_when_it_plainly_is_one_job() {
    let plain = "<html><head><meta property='og:site_name' content='Vendor Contoh'></head><body><main><h1>QA Treasury</h1>
        <h2>Persyaratan</h2><ul><li>Pernah menguji Murex atau Calypso</li></ul><p>Batas lamaran: 5 Januari 2099</p><p>Lamar lewat formulir ini.</p></main></body></html>";
    let job = page("https://karier.vendorcontoh.example/qa-218", plain).unwrap();
    assert_eq!((job.title.as_str(), job.org.as_str(), job.closes.as_deref()), ("QA Treasury", "Vendor Contoh", Some("2099-01-05")));
    assert_eq!(job.needs, ["Pernah menguji Murex atau Calypso"]);
    for other in [
        "<h1>Karier</h1><p>Bergabunglah dengan kami dan lihat semua posisi yang dibuka tahun ini.</p>",
        "<h1>Masuk</h1><form><input type=password></form>",
        "<h1>404</h1><p>Halaman tidak ditemukan</p>",
        "<h1>Job not found</h1><p>Search for other jobs or apply for one of these.</p>",
    ] {
        assert!(page("https://a.example/1", other).is_none(), "{other}");
    }
    let two = DATA.replace("\"@graph\":[", "\"@graph\":[{\"@type\":\"JobPosting\",\"title\":\"Other\"},");
    assert!(page("https://a.example/1", &two).is_none(), "a list has no facts of its own");
}

#[test]
fn portals_are_never_the_employer() {
    assert!(!official("id.jobstreet.com", "Jobstreet", true) && !official("glints.com", "Glints", false));
    assert!(official("karier.bca.co.id", "PT Bank BCA", false) && official("boards.greenhouse.io", "Acme", false));
    assert!(official("careers.bankmandiri.co.id", "Bank Mandiri", false));
    assert!(!official("blog.example", "Bank Mandiri", false) && official("blog.example", "Bank Mandiri", true));
}

#[test]
fn a_list_of_jobs_leads_only_to_pages_that_may_fit() {
    let html = r##"<a href="/jobs/ba-treasury">Business Analyst Treasury</a><a href="/jobs/guard">Security Guard</a>
        <a href="https://other.example/treasury">Treasury</a><a href="#treasury">Treasury</a><a href="/job/77-opics-support?x=1">Lihat</a>"##;
    let page = Url::parse("https://karier.bankcontoh.example/jobs").unwrap();
    let found = links(&page, html, &|words| words.to_lowercase().contains("treasury") || words.contains("opics"));
    let found: Vec<&str> = found.iter().map(Url::as_str).collect();
    assert_eq!(found, ["https://karier.bankcontoh.example/jobs/ba-treasury", "https://karier.bankcontoh.example/job/77-opics-support?x=1"]);
}

#[test]
fn a_portal_that_only_marks_a_job_as_closed_is_understood() {
    let with = |mark: &str| {
        let html = format!(
            "<html><head><meta property='og:title' content='IT Business Analyst at PT Contoh Teknologi'></head><body><main><h1>IT Business Analyst</h1>{mark}
             <h2>Kualifikasi</h2><ul><li>Pengalaman minimal tiga tahun di perbankan</li></ul><p>Lamar sekarang</p></main></body></html>"
        );
        page("https://www.kalibrr.com/id-ID/c/contoh/jobs/1/it-business-analyst", &html).unwrap()
    };
    let job = with("<p>Full time</p>");
    assert_eq!((job.org.as_str(), job.official, job.shut), ("PT Contoh Teknologi", false, None));
    assert_eq!(with("<p>Ditutup.</p>").shut.as_deref(), Some("Ditutup."));
    assert!(with("<p>Berakhir 4 bulan lalu</p>").shut.is_some());
    assert!(with("<p>Ditutup 5 hari lagi</p>").shut.is_none());
}
