
#[test]
fn zz_bench_flows() {
    for nodes in [10, 60, 200, 600] {
        let mut flow = String::from("flowchart TD");
        for n in 1..nodes { flow.push_str(&format!("\n    N{}[Langkah nomor {}] --> N{n}[Langkah nomor {n}]", n / 2, n / 2)); }
        let body = format!("Halo\n\n```mermaid\n{flow}\n```\n\nakhir");
        let start = std::time::Instant::now();
        for _ in 0..20 { std::hint::black_box(crate::pages::notes_text::parts(&body)); }
        let parse = start.elapsed().as_micros() / 20;
        let mut page = Window::open(&body);
        page.settle();
        let start = std::time::Instant::now();
        for _ in 0..20 { page.type_in("a"); }
        println!("BENCH nodes {nodes} parts {parse} us, a typed letter {} ms", start.elapsed().as_millis() / 20);
    }
}
