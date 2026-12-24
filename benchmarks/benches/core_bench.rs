use criterion::{Criterion, criterion_group, criterion_main};

fn bootstrap_benchmark(c: &mut Criterion) {
    c.bench_function("schema_version_read", |b| {
        b.iter(|| std::hint::black_box(forgecue::DOMAIN_SCHEMA_VERSION));
    });
}

criterion_group!(benches, bootstrap_benchmark);
criterion_main!(benches);
