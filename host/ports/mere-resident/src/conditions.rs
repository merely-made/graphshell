use std::sync::Mutex;
use std::time::Instant;

use mesh::{DeviceConditions, DevicePolicy, NetworkClass};
use distillery::mesh_host::ConditionSource;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum SignalProvenance {
    Sensed,
    Stated,
    Absent,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct ConditionCoverage {
    pub idle: SignalProvenance,
    pub battery: SignalProvenance,
    pub thermal: SignalProvenance,
    pub network: SignalProvenance,
    pub bandwidth: SignalProvenance,
}

impl ConditionCoverage {
    pub fn all_absent() -> Self {
        Self {
            idle: SignalProvenance::Absent,
            battery: SignalProvenance::Absent,
            thermal: SignalProvenance::Absent,
            network: SignalProvenance::Absent,
            bandwidth: SignalProvenance::Absent,
        }
    }
}

impl Default for ConditionCoverage {
    fn default() -> Self {
        Self::all_absent()
    }
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct StatedConditions {
    pub idle_ms: Option<u64>,
    pub battery_pct: Option<u8>,
    pub on_mains: Option<bool>,
    pub thermal_c: Option<u16>,
    pub network: Option<NetworkClass>,
    pub bandwidth_in_use_kbps: Option<u32>,
}

pub const ABSENT_IDLE_MS: u64 = 0;
pub const ABSENT_BATTERY_PCT: u8 = 0;
pub const ABSENT_ON_MAINS: bool = false;
pub const ABSENT_THERMAL_C: u16 = u16::MAX;
pub const ABSENT_NETWORK: NetworkClass = NetworkClass::Offline;
pub const ABSENT_BANDWIDTH_IN_USE_KBPS: u32 = u32::MAX;

#[derive(Debug)]
pub struct DeviceConditionSensor {
    stated: StatedConditions,
    last: Mutex<ConditionCoverage>,
    bandwidth: Mutex<BandwidthState>,
}

#[derive(Clone, Copy, Debug)]
struct BandwidthSample {
    at: Instant,
    total_octets: u64,
}

#[derive(Clone, Copy, Debug, Default)]
struct BandwidthState {
    previous: Option<BandwidthSample>,
    rate_kbps: Option<u32>,
}

const MIN_BANDWIDTH_INTERVAL_MS: u128 = 100;

impl DeviceConditionSensor {
    pub fn new(stated: StatedConditions) -> Self {
        let sensor = Self {
            stated,
            last: Mutex::new(ConditionCoverage::all_absent()),
            bandwidth: Mutex::new(BandwidthState::default()),
        };
        let _ = sensor.sense();
        sensor
    }

    pub fn coverage(&self) -> ConditionCoverage {
        *self.last.lock().expect("condition coverage lock")
    }

    pub fn stated(&self) -> StatedConditions {
        self.stated
    }

    pub fn sense(&self) -> (DeviceConditions, ConditionCoverage) {
        let stated = self.stated;

        let (idle_ms, idle) = match sensed::idle_ms() {
            Some(ms) => (ms, SignalProvenance::Sensed),
            None => match stated.idle_ms {
                Some(ms) => (ms, SignalProvenance::Stated),
                None => (ABSENT_IDLE_MS, SignalProvenance::Absent),
            },
        };

        let (sensed_mains, sensed_pct) = sensed::power();
        let (battery_pct, on_mains, battery) = match decided_battery(sensed_mains, sensed_pct) {
            Some((pct, mains)) => (pct, mains, SignalProvenance::Sensed),
            None => match decided_battery(
                sensed_mains.or(stated.on_mains),
                sensed_pct.or(stated.battery_pct),
            ) {
                Some((pct, mains)) => (pct, mains, SignalProvenance::Stated),
                None => (
                    ABSENT_BATTERY_PCT,
                    ABSENT_ON_MAINS,
                    SignalProvenance::Absent,
                ),
            },
        };

        let (thermal_c, thermal) = match stated.thermal_c {
            Some(c) => (c, SignalProvenance::Stated),
            None => (ABSENT_THERMAL_C, SignalProvenance::Absent),
        };

        let (network, network_provenance) = merge_network(sensed::network(), stated.network);

        let (bandwidth_in_use_kbps, bandwidth) = self.bandwidth_reading();

        let coverage = ConditionCoverage {
            idle,
            battery,
            thermal,
            network: network_provenance,
            bandwidth,
        };
        let conditions = DeviceConditions {
            idle_ms,
            battery_pct,
            on_mains,
            thermal_c,
            network,
            bandwidth_in_use_kbps,
            local_hour: sensed::local_hour(),
            running_jobs: 0,
        };

        *self.last.lock().expect("condition coverage lock") = coverage;
        (conditions, coverage)
    }

    fn bandwidth_reading(&self) -> (u32, SignalProvenance) {
        let Some(total_octets) = sensed::link_octets() else {
            return match self.stated.bandwidth_in_use_kbps {
                Some(kbps) => (kbps, SignalProvenance::Stated),
                None => (ABSENT_BANDWIDTH_IN_USE_KBPS, SignalProvenance::Absent),
            };
        };

        let at = Instant::now();
        let mut state = self.bandwidth.lock().expect("bandwidth sample lock");

        let mut rate_now = None;
        let rebaseline = match state.previous {
            None => true,
            Some(previous) => {
                let elapsed_ms = at.saturating_duration_since(previous.at).as_millis();
                if elapsed_ms < MIN_BANDWIDTH_INTERVAL_MS {
                    false
                } else {
                    rate_now = total_octets
                        .checked_sub(previous.total_octets)
                        .map(|delta| kbps_over(delta, elapsed_ms));
                    true
                }
            },
        };
        if rebaseline {
            state.previous = Some(BandwidthSample { at, total_octets });
        }
        if rate_now.is_some() {
            state.rate_kbps = rate_now;
        }

        let value = rate_now
            .or(state.rate_kbps)
            .or(self.stated.bandwidth_in_use_kbps)
            .unwrap_or(ABSENT_BANDWIDTH_IN_USE_KBPS);
        (value, SignalProvenance::Sensed)
    }
}

fn kbps_over(delta_octets: u64, elapsed_ms: u128) -> u32 {
    let bits = u128::from(delta_octets).saturating_mul(8);
    u32::try_from(bits / elapsed_ms.max(1)).unwrap_or(u32::MAX)
}

impl ConditionSource for DeviceConditionSensor {
    fn conditions(&self) -> DeviceConditions {
        self.sense().0
    }
}

fn decided_battery(on_mains: Option<bool>, battery_pct: Option<u8>) -> Option<(u8, bool)> {
    match on_mains {
        Some(true) => Some((battery_pct.unwrap_or(ABSENT_BATTERY_PCT), true)),
        Some(false) => battery_pct.map(|pct| (pct, false)),
        None => None,
    }
}

fn merge_network(
    sensed: Option<NetworkClass>,
    stated: Option<NetworkClass>,
) -> (NetworkClass, SignalProvenance) {
    match (sensed, stated) {
        (Some(sensed), Some(stated)) if stated < sensed => (stated, SignalProvenance::Stated),
        (Some(sensed), _) => (sensed, SignalProvenance::Sensed),
        (None, Some(stated)) => (stated, SignalProvenance::Stated),
        (None, None) => (ABSENT_NETWORK, SignalProvenance::Absent),
    }
}

pub fn validate_policy_coverage(
    policy: &DevicePolicy,
    coverage: &ConditionCoverage,
) -> Result<(), String> {
    let rules = [
        (policy.min_idle_ms > 0, "min_idle_ms", "idle", coverage.idle),
        (
            policy.min_battery_pct > 0,
            "min_battery_pct",
            "battery",
            coverage.battery,
        ),
        (
            policy.max_thermal_c > 0,
            "max_thermal_c",
            "thermal",
            coverage.thermal,
        ),
        (
            policy.min_network > NetworkClass::Offline,
            "min_network",
            "network",
            coverage.network,
        ),
        (
            policy.max_bandwidth_in_use_kbps > 0,
            "max_bandwidth_in_use_kbps",
            "bandwidth",
            coverage.bandwidth,
        ),
    ];

    let missing: Vec<String> = rules
        .into_iter()
        .filter(|(enabled, _, _, provenance)| *enabled && *provenance == SignalProvenance::Absent)
        .map(|(_, rule, signal, _)| {
            format!(
                "policy rule `{rule}` is enabled but the `{signal}` signal is absent \
                 (this build cannot sense it and the owner has not stated a value)"
            )
        })
        .collect();

    if missing.is_empty() {
        Ok(())
    } else {
        Err(missing.join("; "))
    }
}

pub fn input_idle() -> Option<std::time::Duration> {
    sensed::idle_ms().map(std::time::Duration::from_millis)
}

#[cfg(windows)]
mod sensed {
    use mesh::NetworkClass;
    use windows::Win32::Foundation::{ERROR_BUFFER_OVERFLOW, NO_ERROR};
    use windows::Win32::NetworkManagement::IpHelper::{
        GAA_FLAG_INCLUDE_GATEWAYS, GAA_FLAG_SKIP_ANYCAST, GAA_FLAG_SKIP_DNS_SERVER,
        GAA_FLAG_SKIP_FRIENDLY_NAME, GAA_FLAG_SKIP_MULTICAST, GetAdaptersAddresses, GetIfEntry2,
        IF_TYPE_ETHERNET_CSMACD, IF_TYPE_IEEE80211, IF_TYPE_SOFTWARE_LOOPBACK, IF_TYPE_TUNNEL,
        IP_ADAPTER_ADDRESSES_LH, MIB_IF_ROW2,
    };
    use windows::Win32::NetworkManagement::Ndis::IfOperStatusUp;
    use windows::Win32::System::Power::{GetSystemPowerStatus, SYSTEM_POWER_STATUS};
    use windows::Win32::System::SystemInformation::{GetLocalTime, GetTickCount64};
    use windows::Win32::UI::Input::KeyboardAndMouse::{GetLastInputInfo, LASTINPUTINFO};

    pub(super) fn idle_ms() -> Option<u64> {
        let mut info = LASTINPUTINFO {
            cbSize: u32::try_from(size_of::<LASTINPUTINFO>()).ok()?,
            dwTime: 0,
        };
        if !unsafe { GetLastInputInfo(&mut info) }.as_bool() {
            return None;
        }
        let now = unsafe { GetTickCount64() };
        let now_low = now as u32;
        Some(u64::from(now_low.wrapping_sub(info.dwTime)))
    }

    pub(super) fn power() -> (Option<bool>, Option<u8>) {
        let mut status = SYSTEM_POWER_STATUS::default();
        if unsafe { GetSystemPowerStatus(&mut status) }.is_err() {
            return (None, None);
        }
        let on_mains = match status.ACLineStatus {
            0 => Some(false),
            1 => Some(true),
            _ => None,
        };
        let battery_pct = match status.BatteryLifePercent {
            255 => None,
            pct => Some(pct.min(100)),
        };
        (on_mains, battery_pct)
    }

    pub(super) fn network() -> Option<NetworkClass> {
        let buffer = adapter_buffer()?;
        unsafe { classify(buffer.as_ptr().cast::<IP_ADAPTER_ADDRESSES_LH>()) }
    }

    fn adapter_buffer() -> Option<Vec<u64>> {
        const AF_UNSPEC: u32 = 0;
        const START_WORDS: usize = 15 * 1024 / size_of::<u64>();

        let flags = GAA_FLAG_INCLUDE_GATEWAYS
            | GAA_FLAG_SKIP_ANYCAST
            | GAA_FLAG_SKIP_MULTICAST
            | GAA_FLAG_SKIP_DNS_SERVER
            | GAA_FLAG_SKIP_FRIENDLY_NAME;

        let mut buffer: Vec<u64> = vec![0; START_WORDS];
        for _ in 0..3 {
            let mut size = u32::try_from(size_of_val(buffer.as_slice())).ok()?;
            let rc = unsafe {
                GetAdaptersAddresses(
                    AF_UNSPEC,
                    flags,
                    None,
                    Some(buffer.as_mut_ptr().cast::<IP_ADAPTER_ADDRESSES_LH>()),
                    &mut size,
                )
            };
            if rc == ERROR_BUFFER_OVERFLOW.0 {
                let words = usize::try_from(size).ok()? / size_of::<u64>() + 1;
                buffer.resize(words, 0);
                continue;
            }
            if rc != NO_ERROR.0 {
                return None;
            }
            return Some(buffer);
        }
        None
    }

    fn is_usable_uplink(entry: &IP_ADAPTER_ADDRESSES_LH) -> bool {
        entry.OperStatus == IfOperStatusUp
            && entry.IfType != IF_TYPE_SOFTWARE_LOOPBACK
            && entry.IfType != IF_TYPE_TUNNEL
            && !entry.FirstGatewayAddress.is_null()
    }

    unsafe fn classify(head: *const IP_ADAPTER_ADDRESSES_LH) -> Option<NetworkClass> {
        let mut best: Option<NetworkClass> = None;
        let mut unnameable = false;
        let mut adapter = head;
        while !adapter.is_null() {
            let entry = unsafe { &*adapter };
            adapter = entry.Next.cast_const();

            if !is_usable_uplink(entry) {
                continue;
            }
            let class = match entry.IfType {
                IF_TYPE_ETHERNET_CSMACD => NetworkClass::Wired,
                IF_TYPE_IEEE80211 => NetworkClass::Wifi,
                _ => {
                    unnameable = true;
                    continue;
                },
            };
            best = Some(best.map_or(class, |seen| seen.max(class)));
        }
        match best {
            Some(class) => Some(class),
            None if unnameable => None,
            None => Some(NetworkClass::Offline),
        }
    }

    pub(super) fn link_octets() -> Option<u64> {
        let buffer = adapter_buffer()?;
        unsafe { sum_octets(buffer.as_ptr().cast::<IP_ADAPTER_ADDRESSES_LH>()) }
    }

    unsafe fn sum_octets(head: *const IP_ADAPTER_ADDRESSES_LH) -> Option<u64> {
        let mut total: u64 = 0;
        let mut adapter = head;
        while !adapter.is_null() {
            let entry = unsafe { &*adapter };
            adapter = entry.Next.cast_const();

            if !is_usable_uplink(entry) {
                continue;
            }
            let mut row = MIB_IF_ROW2 {
                InterfaceLuid: entry.Luid,
                ..Default::default()
            };
            if unsafe { GetIfEntry2(&mut row) } != NO_ERROR {
                return None;
            }
            total = total
                .saturating_add(row.InOctets)
                .saturating_add(row.OutOctets);
        }
        Some(total)
    }

    pub(super) fn local_hour() -> u8 {
        let now = unsafe { GetLocalTime() };
        (now.wHour % 24) as u8
    }
}

#[cfg(not(windows))]
mod sensed {
    use chrono::{Local, Timelike};
    use mesh::NetworkClass;

    pub(super) fn idle_ms() -> Option<u64> {
        None
    }

    pub(super) fn power() -> (Option<bool>, Option<u8>) {
        (None, None)
    }

    pub(super) fn network() -> Option<NetworkClass> {
        None
    }

    pub(super) fn link_octets() -> Option<u64> {
        None
    }

    pub(super) fn local_hour() -> u8 {
        (Local::now().hour() % 24) as u8
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn coverage_with(thermal: SignalProvenance) -> ConditionCoverage {
        ConditionCoverage {
            thermal,
            ..ConditionCoverage::all_absent()
        }
    }

    #[test]
    fn an_enabled_rule_on_an_absent_signal_is_refused_by_name() {
        let mut policy = DevicePolicy::permissive();
        policy.max_thermal_c = 85;

        let refusal = validate_policy_coverage(&policy, &coverage_with(SignalProvenance::Absent))
            .expect_err("a thermal limit on a device with no thermal reading is not a policy");
        assert!(refusal.contains("thermal"), "{refusal}");
        assert!(refusal.contains("max_thermal_c"), "{refusal}");
    }

    #[test]
    fn the_same_absent_signal_passes_once_its_rule_is_disabled() {
        let mut policy = DevicePolicy::permissive();
        policy.max_thermal_c = 0;
        assert_eq!(
            validate_policy_coverage(&policy, &coverage_with(SignalProvenance::Absent)),
            Ok(())
        );
    }

    #[test]
    fn a_permissive_policy_needs_no_signals_at_all() {
        assert_eq!(
            validate_policy_coverage(
                &DevicePolicy::permissive(),
                &ConditionCoverage::all_absent()
            ),
            Ok(()),
            "a device that lends unconditionally decides on nothing"
        );
    }

    #[test]
    fn quiet_hours_alone_never_refuses_a_policy() {
        use mesh::QuietHours;

        let mut policy = DevicePolicy::permissive();
        policy.quiet_hours = Some(QuietHours {
            start_hour: 22,
            end_hour: 8,
        });
        assert_eq!(
            validate_policy_coverage(&policy, &ConditionCoverage::all_absent()),
            Ok(()),
            "local_hour is always sensed, so quiet hours never rest on a gap"
        );
    }

    #[test]
    fn an_owner_stated_signal_satisfies_an_enabled_rule() {
        let mut policy = DevicePolicy::permissive();
        policy.max_thermal_c = 85;
        assert_eq!(
            validate_policy_coverage(&policy, &coverage_with(SignalProvenance::Stated)),
            Ok(())
        );
    }

    #[test]
    fn every_enabled_rule_is_named_when_several_are_missing() {
        let policy = DevicePolicy::conservative();
        let refusal = validate_policy_coverage(&policy, &ConditionCoverage::all_absent())
            .expect_err("conservative() enables idle, battery, thermal and network");
        for signal in ["idle", "battery", "thermal", "network"] {
            assert!(refusal.contains(signal), "{signal} missing from: {refusal}");
        }
    }

    #[test]
    fn a_stated_metered_link_downgrades_a_sensed_one() {
        for sensed in [NetworkClass::Wifi, NetworkClass::Wired] {
            assert_eq!(
                merge_network(Some(sensed), Some(NetworkClass::Metered)),
                (NetworkClass::Metered, SignalProvenance::Stated),
                "the owner knows about metering and Win32 does not"
            );
        }
    }

    #[test]
    fn a_sensed_link_never_upgrades_a_stated_one() {
        assert_eq!(
            merge_network(Some(NetworkClass::Wired), Some(NetworkClass::Wifi)),
            (NetworkClass::Wifi, SignalProvenance::Stated)
        );
        assert_eq!(
            merge_network(Some(NetworkClass::Offline), Some(NetworkClass::Wifi)),
            (NetworkClass::Offline, SignalProvenance::Sensed),
            "an unplugged cable is a real observation and may downgrade"
        );
        assert_eq!(
            merge_network(None, Some(NetworkClass::Metered)),
            (NetworkClass::Metered, SignalProvenance::Stated)
        );
        assert_eq!(
            merge_network(Some(NetworkClass::Wifi), None),
            (NetworkClass::Wifi, SignalProvenance::Sensed)
        );
        assert_eq!(
            merge_network(None, None),
            (ABSENT_NETWORK, SignalProvenance::Absent)
        );
    }

    #[test]
    fn a_stated_metered_link_survives_a_real_sensing_pass() {
        let sensor = DeviceConditionSensor::new(StatedConditions {
            network: Some(NetworkClass::Metered),
            ..StatedConditions::default()
        });
        let conditions = sensor.conditions();
        assert!(
            conditions.network <= NetworkClass::Metered,
            "sensing must never raise the owner's ceiling, got {:?}",
            conditions.network
        );
        assert_ne!(sensor.coverage().network, SignalProvenance::Absent);
    }

    #[test]
    fn on_mains_alone_decides_the_battery_rule_without_a_percentage() {
        assert_eq!(decided_battery(Some(true), None), Some((0, true)));
        assert_eq!(decided_battery(Some(true), Some(64)), Some((64, true)));
        assert_eq!(decided_battery(Some(false), Some(64)), Some((64, false)));
        assert_eq!(
            decided_battery(Some(false), None),
            None,
            "off mains, the rule's answer is the percentage we do not have"
        );
        assert_eq!(decided_battery(None, Some(64)), None);

        let mut policy = DevicePolicy::permissive();
        policy.min_battery_pct = 40;
        let (pct, mains) = decided_battery(Some(true), None).expect("decided");
        assert_eq!(
            policy.withholding(&DeviceConditions {
                battery_pct: pct,
                on_mains: mains,
                ..DeviceConditions::spare()
            }),
            None,
            "the invented 0 cannot flip the decision while on mains"
        );
    }

    #[test]
    fn unsensed_signals_hold_their_fail_closed_values() {
        let sensor = DeviceConditionSensor::new(StatedConditions::default());
        let (conditions, coverage) = sensor.sense();
        assert_eq!(coverage.thermal, SignalProvenance::Absent);
        assert_eq!(conditions.thermal_c, ABSENT_THERMAL_C);

        let mut thermal_limited = DevicePolicy::permissive();
        thermal_limited.max_thermal_c = 85;
        assert!(
            thermal_limited.withholding(&conditions).is_some(),
            "an absent thermal reading must withhold, not lend"
        );
    }

    #[test]
    fn the_absent_bandwidth_value_withholds_rather_than_lends() {
        let mut policy = DevicePolicy::permissive();
        policy.max_bandwidth_in_use_kbps = 1_000;
        assert!(
            policy
                .withholding(&DeviceConditions {
                    bandwidth_in_use_kbps: ABSENT_BANDWIDTH_IN_USE_KBPS,
                    ..DeviceConditions::spare()
                })
                .is_some(),
            "an absent bandwidth reading must read as a link entirely spoken for"
        );
    }

    #[test]
    fn a_bandwidth_rule_on_an_absent_bandwidth_signal_is_refused_by_name() {
        let mut policy = DevicePolicy::permissive();
        policy.max_bandwidth_in_use_kbps = 5_000;
        let refusal = validate_policy_coverage(&policy, &ConditionCoverage::all_absent())
            .expect_err("a bandwidth ceiling on a device that reads no counters is not a policy");
        assert!(refusal.contains("bandwidth"), "{refusal}");
        assert!(refusal.contains("max_bandwidth_in_use_kbps"), "{refusal}");
    }

    #[test]
    fn a_bandwidth_rate_is_octets_times_eight_over_milliseconds() {
        assert_eq!(kbps_over(125, 1_000), 1);
        assert_eq!(kbps_over(125_000, 1_000), 1_000);
        assert_eq!(kbps_over(0, 1_000), 0);
        assert_eq!(kbps_over(u64::MAX, 100), u32::MAX);
    }

    #[cfg(not(windows))]
    #[test]
    fn with_nothing_sensed_and_nothing_stated_every_signal_is_absent() {
        let sensor = DeviceConditionSensor::new(StatedConditions::default());
        let (conditions, coverage) = sensor.sense();
        assert_eq!(coverage, ConditionCoverage::all_absent());
        assert_eq!(conditions.idle_ms, ABSENT_IDLE_MS);
        assert_eq!(conditions.battery_pct, ABSENT_BATTERY_PCT);
        assert_eq!(conditions.on_mains, ABSENT_ON_MAINS);
        assert_eq!(conditions.thermal_c, ABSENT_THERMAL_C);
        assert_eq!(conditions.network, ABSENT_NETWORK);
        assert_eq!(
            conditions.bandwidth_in_use_kbps,
            ABSENT_BANDWIDTH_IN_USE_KBPS
        );
        assert_eq!(conditions.running_jobs, 0);

        assert!(
            DevicePolicy::conservative()
                .withholding(&conditions)
                .is_some(),
            "a device that knows nothing must lend nothing"
        );
    }

    #[cfg(not(windows))]
    #[test]
    fn stated_values_are_the_whole_reading_off_windows() {
        let sensor = DeviceConditionSensor::new(StatedConditions {
            idle_ms: Some(300_000),
            battery_pct: Some(72),
            on_mains: Some(false),
            thermal_c: Some(51),
            network: Some(NetworkClass::Wifi),
            bandwidth_in_use_kbps: Some(120),
        });
        let (conditions, coverage) = sensor.sense();
        assert_eq!(conditions.idle_ms, 300_000);
        assert_eq!(conditions.battery_pct, 72);
        assert!(!conditions.on_mains);
        assert_eq!(conditions.thermal_c, 51);
        assert_eq!(conditions.network, NetworkClass::Wifi);
        assert_eq!(conditions.bandwidth_in_use_kbps, 120);
        assert_eq!(
            coverage,
            ConditionCoverage {
                idle: SignalProvenance::Stated,
                battery: SignalProvenance::Stated,
                thermal: SignalProvenance::Stated,
                network: SignalProvenance::Stated,
                bandwidth: SignalProvenance::Stated,
            }
        );
        assert_eq!(
            validate_policy_coverage(&DevicePolicy::conservative(), &coverage),
            Ok(()),
            "a fully stated device satisfies every rule it enables"
        );
    }

    #[cfg(windows)]
    #[test]
    fn a_real_sensing_pass_is_shaped_like_a_reading() {
        let sensor = DeviceConditionSensor::new(StatedConditions::default());
        let (conditions, coverage) = sensor.sense();

        assert!(conditions.local_hour < 24, "{}", conditions.local_hour);
        assert!(matches!(
            conditions.network,
            NetworkClass::Offline
                | NetworkClass::Metered
                | NetworkClass::Wifi
                | NetworkClass::Wired
        ));
        assert!(
            conditions.battery_pct <= 100,
            "a sensed percentage is a percentage: {}",
            conditions.battery_pct
        );
        assert_eq!(conditions.running_jobs, 0, "the supervisor owns this");

        assert_eq!(coverage.thermal, SignalProvenance::Absent);
        if coverage.battery == SignalProvenance::Sensed && !conditions.on_mains {
            assert!(conditions.battery_pct <= 100);
        }
        assert_eq!(
            sensor.coverage(),
            coverage,
            "coverage records the last pass"
        );

        assert!(
            [coverage.idle, coverage.battery, coverage.network].contains(&SignalProvenance::Sensed),
            "nothing was sensed on Windows, so the Win32 layer is not working: {coverage:?}"
        );
    }

    #[cfg(windows)]
    #[test]
    fn bandwidth_is_sensed_from_the_very_first_reading() {
        let sensor = DeviceConditionSensor::new(StatedConditions::default());
        assert_eq!(
            sensor.coverage().bandwidth,
            SignalProvenance::Sensed,
            "GetIfEntry2 over the adapter walk did not answer on Windows"
        );
        let mut metered = DevicePolicy::permissive();
        metered.max_bandwidth_in_use_kbps = 10_000;
        assert_eq!(
            validate_policy_coverage(&metered, &sensor.coverage()),
            Ok(()),
            "a device that reads its link counters may carry a bandwidth rule"
        );
    }

    #[cfg(windows)]
    #[test]
    fn a_second_bandwidth_reading_over_a_real_interval_is_a_rate() {
        let sensor = DeviceConditionSensor::new(StatedConditions::default());
        std::thread::sleep(std::time::Duration::from_millis(150));
        let (conditions, coverage) = sensor.sense();

        assert_eq!(coverage.bandwidth, SignalProvenance::Sensed);
        assert_ne!(
            conditions.bandwidth_in_use_kbps, ABSENT_BANDWIDTH_IN_USE_KBPS,
            "the second pass had a real interval and still reported the absent value"
        );
    }

    #[cfg(windows)]
    #[test]
    fn a_sensed_bandwidth_rate_replaces_the_owners_stated_one() {
        const UNREACHABLE_KBPS: u32 = u32::MAX - 1;
        let sensor = DeviceConditionSensor::new(StatedConditions {
            bandwidth_in_use_kbps: Some(UNREACHABLE_KBPS),
            ..StatedConditions::default()
        });
        std::thread::sleep(std::time::Duration::from_millis(150));
        let (conditions, coverage) = sensor.sense();

        assert_eq!(coverage.bandwidth, SignalProvenance::Sensed);
        assert_ne!(
            conditions.bandwidth_in_use_kbps, UNREACHABLE_KBPS,
            "a measured rate must displace the stated one"
        );
    }

    #[cfg(windows)]
    #[test]
    fn a_sensed_idle_reading_is_not_a_wrapped_tick_count() {
        const NEAR_WRAP_MS: u64 = 40 * 24 * 60 * 60 * 1_000;
        let sensor = DeviceConditionSensor::new(StatedConditions::default());
        let (conditions, coverage) = sensor.sense();
        if coverage.idle == SignalProvenance::Sensed {
            assert!(
                conditions.idle_ms < NEAR_WRAP_MS,
                "idle_ms {} looks like a 32-bit tick wrap",
                conditions.idle_ms
            );
        }
    }
}
