use wasmtime::Config;

pub fn embedded(config: &mut Config) {
    config.signals_based_traps(false);
    config.memory_init_cow(false);
    config.memory_reservation(0);
    config.memory_guard_size(0);
    config.memory_reservation_for_growth(0);
}

pub fn guarded(config: &mut Config) {
    config.consume_fuel(true);
    config.epoch_interruption(true);
}
