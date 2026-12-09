use std::fs::File;
use std::io::{Read, Write};
use std::path::Path;

use criterion::{BenchmarkId, Criterion, Throughput, black_box, criterion_group, criterion_main};
use sha2::{Digest, Sha256};

fn make_mp3(path: &Path) {
    let mut file = File::create(path).unwrap();
    let frame = [0_u8; 417];
    for _ in 0..4 {
        file.write_all(&[0xff, 0xfb, 0x90, 0x00]).unwrap();
        file.write_all(&frame[4..]).unwrap();
    }
}

fn sha256_file(path: &Path) -> String {
    let mut file = File::open(path).unwrap();
    let mut hasher = Sha256::new();
    let mut buffer = vec![0_u8; 1024 * 1024];
    loop {
        let count = file.read(&mut buffer).unwrap();
        if count == 0 {
            break;
        }
        hasher.update(&buffer[..count]);
    }
    format!("{:x}", hasher.finalize())
}

fn hash_benchmarks(criterion: &mut Criterion) {
    const FILE_SIZE: usize = 32 * 1024 * 1024;
    let mut fixture = tempfile::NamedTempFile::new().unwrap();
    let chunk = vec![0x5a_u8; 1024 * 1024];
    for _ in 0..(FILE_SIZE / chunk.len()) {
        std::io::Write::write_all(&mut fixture, &chunk).unwrap();
    }
    let path = fixture.path().to_path_buf();

    let mut group = criterion.benchmark_group("single_file_hash");
    group.throughput(Throughput::Bytes(FILE_SIZE as u64));
    group.bench_with_input(
        BenchmarkId::new("rust_blake3", FILE_SIZE),
        &path,
        |b, path| {
            b.iter(|| black_box(opusmate_core::duplicates::hash_file(path).unwrap()));
        },
    );
    group.bench_with_input(
        BenchmarkId::new("rust_sha256_reference", FILE_SIZE),
        &path,
        |b, path| b.iter(|| black_box(sha256_file(path))),
    );
    group.finish();
}

fn library_scan_benchmarks(criterion: &mut Criterion) {
    const FILE_COUNT: usize = 40;
    let source = tempfile::tempdir().unwrap();
    for index in 0..FILE_COUNT {
        make_mp3(&source.path().join(format!("track-{index:02}.mp3")));
    }
    let mut group = criterion.benchmark_group("sqlite_library_scan");
    group.throughput(Throughput::Elements(FILE_COUNT as u64));
    group.bench_function("cold_40_mp3", |b| {
        b.iter_batched(
            || tempfile::tempdir().unwrap(),
            |directory| {
                let result = opusmate_core::library::scan_library(
                    source.path(),
                    &directory.path().join("library.sqlite3"),
                )
                .unwrap();
                black_box(result.total);
            },
            criterion::BatchSize::SmallInput,
        );
    });
    let incremental = tempfile::tempdir().unwrap();
    let database = incremental.path().join("library.sqlite3");
    opusmate_core::library::scan_library(source.path(), &database).unwrap();
    group.bench_function("incremental_40_mp3", |b| {
        b.iter(|| {
            black_box(opusmate_core::library::scan_library(source.path(), &database).unwrap())
        });
    });
    group.finish();
}

criterion_group!(benches, hash_benchmarks, library_scan_benchmarks);
criterion_main!(benches);
