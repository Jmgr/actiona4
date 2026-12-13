use std::{hint::black_box, io, time::Duration};

use criterion::{BatchSize, BenchmarkId, Criterion, Throughput, criterion_group, criterion_main};
use file_format::database::{Database, ReadWriteDatabase};
use tempfile::TempDir;

const CHUNK_SIZES: &[usize] = &[
    16 * 1024,
    64 * 1024,
    256 * 1024,
    1024 * 1024,
    4 * 1024 * 1024,
];
const PAYLOAD_SIZES: &[(&str, usize)] = &[
    ("1KiB", 1024),
    ("1MiB", 1024 * 1024),
    ("32MiB", 32 * 1024 * 1024),
];

struct Fixture {
    _directory: TempDir,
    database: ReadWriteDatabase,
}

impl Fixture {
    fn new(max_chunk_size: usize) -> Self {
        let directory = tempfile::tempdir().expect("create benchmark directory");
        let database = Database::create_with_max_chunk_size(
            &directory.path().join("attachment.sqlite"),
            max_chunk_size,
        )
        .expect("create benchmark database");

        Self {
            _directory: directory,
            database,
        }
    }
}

fn write_attachment(database: &ReadWriteDatabase, payload: &[u8]) -> uuid::Uuid {
    database
        .write_attachment(payload, None::<&fn(u64)>)
        .expect("write attachment")
}

fn read_attachment(database: &ReadWriteDatabase, attachment_id: uuid::Uuid) {
    database
        .read_attachment(attachment_id, io::sink(), None::<&fn(u64)>)
        .expect("read attachment");
}

fn make_payload(size: usize) -> Vec<u8> {
    (0..size)
        .map(|index| u8::try_from(index % 251).expect("remainder is less than 251"))
        .collect()
}

fn attachment_chunk_benches(criterion: &mut Criterion) {
    let payloads = PAYLOAD_SIZES
        .iter()
        .map(|(name, size)| (*name, make_payload(*size)))
        .collect::<Vec<_>>();
    let mut write_group = criterion.benchmark_group("attachment_chunk_write");
    write_group.sample_size(10);
    write_group.measurement_time(Duration::from_secs(10));

    for (payload_name, payload) in &payloads {
        write_group.throughput(Throughput::Bytes(payload.len() as u64));
        for &chunk_size in CHUNK_SIZES {
            write_group.bench_with_input(
                BenchmarkId::new("write", format!("{payload_name}/{}KiB", chunk_size / 1024)),
                &(payload, chunk_size),
                |bench, (payload, chunk_size)| {
                    bench.iter_batched(
                        || Fixture::new(*chunk_size),
                        |fixture| black_box(write_attachment(&fixture.database, payload)),
                        BatchSize::PerIteration,
                    );
                },
            );
        }
    }
    write_group.finish();

    let mut read_group = criterion.benchmark_group("attachment_chunk_read");
    read_group.sample_size(10);
    read_group.measurement_time(Duration::from_secs(10));

    for (payload_name, payload) in &payloads {
        read_group.throughput(Throughput::Bytes(payload.len() as u64));
        for &chunk_size in CHUNK_SIZES {
            read_group.bench_with_input(
                BenchmarkId::new("read", format!("{payload_name}/{}KiB", chunk_size / 1024)),
                &(payload, chunk_size),
                |bench, (payload, chunk_size)| {
                    bench.iter_batched(
                        || {
                            let fixture = Fixture::new(*chunk_size);
                            let attachment_id = write_attachment(&fixture.database, payload);
                            (fixture, attachment_id)
                        },
                        |(fixture, attachment_id)| {
                            read_attachment(&fixture.database, attachment_id);
                        },
                        BatchSize::PerIteration,
                    );
                },
            );
        }
    }
    read_group.finish();
}

criterion_group!(benches, attachment_chunk_benches);
criterion_main!(benches);
