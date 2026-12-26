use super::*;

const IDS: Ids = Ids {
    sequence: 30,
    object: 31,
    position: 32,
    speed: 33,
    frame: 34,
    float: 35,
    long: 36,
    frame_time: 37,
};

#[expect(unsafe_code, reason = "Test fixture has no uninitialized bytes")]
fn atoms(bytes: &[u8]) -> Atoms<'_> {
    // SAFETY: u8 and MaybeUninit<u8> have identical layout and lifetime.
    Atoms(unsafe { slice::from_raw_parts(bytes.as_ptr().cast(), bytes.len()) })
}

fn add(bytes: &mut Vec<u8>, prefix: i64, kind: u32, body: &[u8]) {
    bytes.extend(prefix.to_ne_bytes());
    bytes.extend((body.len() as u32).to_ne_bytes());
    bytes.extend(kind.to_ne_bytes());
    bytes.extend(body);
    bytes.resize(bytes.len().next_multiple_of(8), 0);
}

fn event(bytes: &mut Vec<u8>, offset: i64, speed: Option<f32>, frame: Option<i64>) {
    let mut body = vec![0; 4];
    body.extend(IDS.position.to_ne_bytes());
    if let Some(speed) = speed {
        add(&mut body, IDS.speed.into(), IDS.float, &speed.to_ne_bytes());
    }
    if let Some(frame) = frame {
        add(&mut body, IDS.frame.into(), IDS.long, &frame.to_ne_bytes());
    }
    add(bytes, offset, IDS.object, &body);
}

#[test]
fn splits_at_sample_offsets_and_persists_partial_updates() {
    let mut clock = Clock::default();
    let mut bytes = vec![0; 8];
    event(&mut bytes, 0, Some(0.), Some(0));
    event(&mut bytes, 3, Some(1.), None);
    event(&mut bytes, 7, Some(0.), None);
    event(&mut bytes, 12, Some(-1.), Some(1000));
    event(&mut bytes, 16, Some(0.), None);
    let mut slices = Vec::new();
    clock.segments(Some((IDS, atoms(&bytes))), 16, |range, state| {
        slices.push((range, state))
    });
    assert_eq!(
        slices,
        [
            (0..3, Transport::Free),
            (3..7, Transport::Playing),
            (7..12, Transport::Stopped),
            (12..16, Transport::Playing),
            (16..16, Transport::Stopped),
        ]
    );
    clock.segments(Some((IDS, atoms(&[0; 8]))), 16, |range, state| {
        assert_eq!(range, 0..16);
        assert_eq!(state, Transport::Stopped);
    });
    bytes.truncate(8);
    event(&mut bytes, 0, None, Some(0));
    clock.segments(Some((IDS, atoms(&bytes))), 0, |_, state| {
        assert_eq!(state, Transport::Free)
    });
    bytes.truncate(8);
    event(&mut bytes, 0, Some(0.), Some(200));
    clock.segments(Some((IDS, atoms(&bytes))), 0, |_, state| {
        assert_eq!(state, Transport::Stopped)
    });
    clock.segments(None, 1, |_, state| assert_eq!(state, Transport::Free));
}

#[test]
fn skips_bad_events_and_accepts_subsequent_position_without_allocating() {
    let mut bytes = vec![0; 8];
    bytes[..4].copy_from_slice(&IDS.frame_time.to_ne_bytes());
    event(&mut bytes, -1, Some(1.), None);
    event(&mut bytes, 92, Some(1.), None);
    add(&mut bytes, 0, 77, &[0; 3]);
    add(&mut bytes, 1, IDS.object, &[0; 9]);
    event(&mut bytes, 2, Some(f32::NAN), Some(42));
    event(&mut bytes, 3, Some(0.), Some(1));
    event(&mut bytes, 2, Some(1.), None);
    let counts = allocation_counter::measure(|| {
        let mut seen = 0;
        Clock::default().segments(Some((IDS, atoms(&bytes))), 4, |range, state| {
            seen += 1;
            match seen {
                1 => assert_eq!((range, state), (0..3, Transport::Free)),
                2 => assert_eq!((range, state), (3..4, Transport::Stopped)),
                _ => panic!("extra render slice"),
            }
        });
        assert_eq!(seen, 2);
    });
    assert_eq!(counts.count_total, 0);
}

#[test]
fn invalid_unit_length_type_or_truncated_body_never_partially_applies() {
    let mut bytes = vec![0; 8];
    event(&mut bytes, 0, Some(0.), Some(4));
    let without_time = |s: &[u8]| {
        Clock::default().segments(Some((IDS, atoms(s))), 128, |range, state| {
            assert_eq!(range, 0..128);
            assert_eq!(state, Transport::Free);
        });
    };
    for len in 0..bytes.len() {
        without_time(&bytes[..len]);
    }
    // Unsupported beat units, oversized event/property sizes, invalid types,
    // incorrect float width and a truncated final property within the object.
    for (offset, value) in [
        (0, 999),
        (16, u32::MAX),
        (40, u32::MAX),
        (44, IDS.long),
        (40, 8),
        (68, IDS.float),
        (16, 55),
    ] {
        let mut bad = bytes.clone();
        bad[offset..offset + 4].copy_from_slice(&value.to_ne_bytes());
        without_time(&bad);
    }
}
