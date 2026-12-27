//! Reading, writing, comparing and dropping documents, against other parsers.
//!
//! `cargo bench --package jstrict-benches` measures the generated documents, and with `JSTRICT_CORPUS` also those of the
//! corpus. The other parsers read into the value that a program would change: `serde_json::Value`, `sonic_rs::Value` and
//! `simd_json::OwnedValue`.
//!
//! `serde_json` has two builds. The default one, which most programs have, sorts the members of an object and keeps a
//! number as a double or an integer of 64 bits. With `--features exact` it keeps order and text, like jstrict, and
//! allocates for each number. cargo builds a crate once with one set of features, so each build takes a run of its own,
//! and criterion keeps the results of both side by side.

mod documents;

use std::hint::black_box;

use criterion::{BatchSize, BenchmarkGroup, Criterion, Throughput, criterion_group, criterion_main, measurement::WallTime};
use documents::{Documents, Random, all, shuffled};
use jstrict::{Document, Value};
use jstrict_0_16::{Print, parse::parse_slice_value};
use simd_json::prelude::Writable;

/// The name of `serde_json` in the results.
const SERDE_JSON: &str = if cfg!(feature = "exact") { "serde_json, exact" } else { "serde_json" };

/// Reads the documents with one parser, in another order each time.
fn read<T>(group: &mut BenchmarkGroup<'_, WallTime>, name: &str, documents: &Documents, read: impl Fn(&[u8]) -> Option<T>) {
    let mut random = Random::new();
    group.bench_function(name, |bencher| {
        bencher.iter_batched(
            || shuffled(&documents.texts, &mut random),
            |texts| {
                for text in &texts {
                    black_box(read(black_box(text)));
                }
                texts
            },
            BatchSize::SmallInput,
        );
    });
}

/// The values of the documents, all of which the parser `name` has to take.
fn values<T>(name: &str, documents: &Documents, read: impl Fn(&[u8]) -> Option<T>) -> Vec<T> {
    let values: Vec<T> = documents.texts.iter().filter_map(|text| read(text)).collect();
    assert_eq!(values.len(), documents.texts.len(), "{name} refuses a document");
    values
}

/// Writes the values of the documents with one parser, in another order each time.
fn write<T, W>(group: &mut BenchmarkGroup<'_, WallTime>, name: &str, documents: &Documents, read: impl Fn(&[u8]) -> Option<T>, write: impl Fn(&T) -> W) {
    let values = values(name, documents, read);
    let mut random = Random::new();
    group.bench_function(name, |bencher| {
        bencher.iter_batched(
            || shuffled(&values, &mut random),
            |values| {
                for value in &values {
                    black_box(write(black_box(value)));
                }
                values
            },
            BatchSize::SmallInput,
        );
    });
}

/// Compares the values of the documents with those of a second read, in another order each time.
fn equal<T: PartialEq>(group: &mut BenchmarkGroup<'_, WallTime>, name: &str, documents: &Documents, read: impl Fn(&[u8]) -> Option<T>) {
    let pairs: Vec<(T, T)> = values(name, documents, &read).into_iter().zip(values(name, documents, &read)).collect();
    let mut random = Random::new();
    group.bench_function(name, |bencher| {
        bencher.iter_batched(
            || shuffled(&pairs, &mut random),
            |pairs| {
                for (left, right) in &pairs {
                    black_box(black_box(left) == black_box(right));
                }
                pairs
            },
            BatchSize::SmallInput,
        );
    });
}

/// Drops the values of the documents.
fn drop_values<T>(group: &mut BenchmarkGroup<'_, WallTime>, name: &str, documents: &Documents, read: impl Fn(&[u8]) -> Option<T>) {
    group.bench_function(name, |bencher| {
        bencher.iter_batched(|| values(name, documents, &read), drop, BatchSize::SmallInput);
    });
}

/// Measures every parser on every group of documents.
fn compare(criterion: &mut Criterion) {
    let jstrict = |text: &[u8]| Value::parse(text).ok();
    let document = |text: &[u8]| Document::parse(text).ok();
    let jstrict_0_16 = |text: &[u8]| parse_slice_value(text).ok();
    let serde = |text: &[u8]| serde_json::from_slice::<serde_json::Value>(text).ok();
    let sonic = |text: &[u8]| sonic_rs::from_slice::<sonic_rs::Value>(text).ok();
    // It decodes strings in place, so it needs a copy of the text.
    let simd = |text: &[u8]| simd_json::to_owned_value(&mut text.to_vec()).ok();
    for documents in all() {
        let mut group = criterion.benchmark_group(format!("read {}", documents.name));
        group.throughput(Throughput::Bytes(documents.bytes()));
        read(&mut group, "jstrict, document", &documents, document);
        read(&mut group, "jstrict, value", &documents, jstrict);
        read(&mut group, "jstrict 0.16", &documents, jstrict_0_16);
        read(&mut group, SERDE_JSON, &documents, serde);
        read(&mut group, "sonic-rs", &documents, sonic);
        read(&mut group, "simd-json", &documents, simd);
        group.finish();

        let mut group = criterion.benchmark_group(format!("write {}", documents.name));
        group.throughput(Throughput::Bytes(documents.bytes()));
        write(&mut group, "jstrict, document", &documents, document, ToString::to_string);
        write(&mut group, "jstrict, value", &documents, jstrict, ToString::to_string);
        write(&mut group, "jstrict 0.16", &documents, jstrict_0_16, |value| value.compact_print().to_string());
        write(&mut group, SERDE_JSON, &documents, serde, serde_json::to_string);
        write(&mut group, "sonic-rs", &documents, sonic, sonic_rs::to_string);
        write(&mut group, "simd-json", &documents, simd, Writable::encode);
        group.finish();

        let mut group = criterion.benchmark_group(format!("indent {}", documents.name));
        group.throughput(Throughput::Bytes(documents.bytes()));
        write(&mut group, "jstrict, document", &documents, document, |document| format!("{document:#}"));
        write(&mut group, "jstrict, value", &documents, jstrict, |value| format!("{value:#}"));
        write(&mut group, "jstrict 0.16", &documents, jstrict_0_16, |value| value.pretty_print().to_string());
        write(&mut group, SERDE_JSON, &documents, serde, serde_json::to_string_pretty);
        write(&mut group, "sonic-rs", &documents, sonic, sonic_rs::to_string_pretty);
        write(&mut group, "simd-json", &documents, simd, Writable::encode_pp);
        group.finish();

        let mut group = criterion.benchmark_group(format!("equal {}", documents.name));
        group.throughput(Throughput::Bytes(documents.bytes()));
        equal(&mut group, "jstrict, document", &documents, document);
        equal(&mut group, "jstrict, value", &documents, jstrict);
        equal(&mut group, "jstrict 0.16", &documents, jstrict_0_16);
        equal(&mut group, SERDE_JSON, &documents, serde);
        equal(&mut group, "sonic-rs", &documents, sonic);
        equal(&mut group, "simd-json", &documents, simd);
        group.finish();

        let mut group = criterion.benchmark_group(format!("drop {}", documents.name));
        group.throughput(Throughput::Bytes(documents.bytes()));
        drop_values(&mut group, "jstrict, document", &documents, document);
        drop_values(&mut group, "jstrict, value", &documents, jstrict);
        drop_values(&mut group, "jstrict 0.16", &documents, jstrict_0_16);
        drop_values(&mut group, SERDE_JSON, &documents, serde);
        drop_values(&mut group, "sonic-rs", &documents, sonic);
        drop_values(&mut group, "simd-json", &documents, simd);
        group.finish();
    }
}

criterion_group!(benches, compare);
criterion_main!(benches);
