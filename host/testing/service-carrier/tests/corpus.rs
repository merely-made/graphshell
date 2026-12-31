//! The corpus is transient. Reject metadata over budget before allocating.
use std::{env, fs::File, io::Read, time::Duration};
use wit_bindgen_wrpc::bytes::Bytes;

pub fn deadline() -> Duration {
    Duration::from_secs(env::var("P6_DEADLINE_SECS").unwrap().parse().unwrap())
}

pub fn load() -> Bytes {
    let mut file = File::open(env::var_os("P6_KEYFRAME").unwrap()).unwrap();
    let size = usize::try_from(file.metadata().unwrap().len()).unwrap();
    assert!((1..=256 * 1024 * 1024).contains(&size));
    let mut data = vec![0; size];
    file.read_exact(&mut data).unwrap();
    assert_eq!(file.read(&mut [0]).unwrap(), 0);
    let hash = chirograph::ContentHash::of(&data);
    assert_eq!(hash.to_string(), env::var("P6_DIGEST").unwrap());
    println!("native: keyframe={size} blake3={hash}");
    data.into()
}
