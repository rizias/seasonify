use super::{FlightEnd, FlightPath};

#[test]
fn swept_contacts_are_ordered_and_ignore_continuing_overlap() {
    let path = FlightPath {
        start: [10.0, 40.0],
        delta: [250.0, 0.0],
        end: FlightEnd::InFlight,
    };
    assert_eq!(path.contact([120.0, 40.0], 10.0, None), Some(100.0));
    assert_eq!(path.contact([180.0, 40.0], 10.0, None), Some(160.0));
    assert_eq!(path.contact([120.0, 51.0], 10.0, None), None);
    assert_eq!(path.contact([271.0, 40.0], 10.0, None), None);
    assert_eq!(path.contact([10.0, 41.0], 10.0, None), Some(0.0));
    assert_eq!(path.contact([10.0, 41.0], 10.0, Some([10.0, 41.0])), None);
    assert_eq!(
        path.contact([10.0, 41.0], 10.0, Some([10.0, 52.0])),
        Some(0.0)
    );
}
