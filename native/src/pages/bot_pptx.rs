//! PPTX export and data charts (#369). Stub so the red test commit compiles.
#![allow(dead_code, unused_variables)]

use super::calc_engine::Table;
use std::path::{Path, PathBuf};

#[derive(Debug, Clone, Copy, PartialEq)]
pub enum ChartKind {
    Line,
    Bar,
    Pie,
}

#[derive(Debug, Clone, Copy, PartialEq)]
pub enum SlideKind {
    Cover,
    Summary,
    Chart(ChartKind),
    Table,
    Recommendations,
}

#[derive(Debug, Clone, Default)]
pub struct Brand {
    pub accent: String,
    pub palette: Vec<String>,
    pub logo_png: Option<Vec<u8>>,
}

impl Brand {
    pub fn vestra() -> Brand {
        Brand::default()
    }
}

#[derive(Debug, Clone, Default)]
pub struct Series {
    pub name: String,
    pub values: Vec<Option<f64>>,
    pub forecast: bool,
}

#[derive(Debug, Clone, Default)]
pub struct Chart {
    pub kind: Option<ChartKind>,
    pub svg: String,
    pub png: Vec<u8>,
    pub labels: Vec<String>,
    pub series: Vec<Series>,
}

#[derive(Debug, Clone)]
pub struct Slide {
    pub kind: SlideKind,
    pub title: String,
    pub text: String,
    pub chart: Option<usize>,
}

#[derive(Debug, Clone, Default)]
pub struct Deck {
    pub pptx: Vec<u8>,
    pub slides: Vec<Slide>,
    pub charts: Vec<Chart>,
    pub outline: Vec<String>,
}

#[derive(Debug, Clone, Default)]
pub struct Pending {
    pub name: String,
    pub bytes: Vec<u8>,
    pub outline: Vec<String>,
    pub slides: usize,
    pub saved: Option<PathBuf>,
}

pub fn format_rp(value: f64) -> String {
    String::new()
}

pub fn format_pct(value: f64) -> String {
    String::new()
}

pub fn render_chart(
    kind: ChartKind,
    title: &str,
    labels: &[String],
    series: &[Series],
    brand: &Brand,
) -> Result<Chart, String> {
    Ok(Chart::default())
}

pub fn build_deck(table: &Table, title: &str, brand: &Brand) -> Result<Deck, String> {
    Ok(Deck::default())
}

pub fn docx_with_chart(title: &str, body: &str, chart: &Chart) -> Result<Vec<u8>, String> {
    Ok(Vec::new())
}

pub fn read_sales(bytes: &[u8]) -> Result<Table, String> {
    Ok(Table::default())
}

pub fn presentation_output(prompt: &str) -> bool {
    false
}

pub fn propose(folder: &Path, title: &str, deck: &Deck) -> Pending {
    Pending::default()
}

pub fn accept(folder: &Path, pending: &mut Pending, overwrite: bool) -> Result<PathBuf, String> {
    Err("stub".into())
}

pub fn reject(pending: &mut Pending) {}

pub fn progress(slides: usize) -> String {
    String::new()
}
