pub type PortableRect = euclid::default::Rect<f32>;

pub type PortablePoint = euclid::default::Point2D<f32>;

pub type PortableSize = euclid::default::Size2D<f32>;

pub type PortableVector = euclid::default::Vector2D<f32>;

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn rect_constructs_with_origin_and_size() {
        let r = PortableRect::new(
            PortablePoint::new(10.0, 20.0),
            PortableSize::new(300.0, 200.0),
        );
        assert_eq!(r.origin.x, 10.0);
        assert_eq!(r.origin.y, 20.0);
        assert_eq!(r.size.width, 300.0);
        assert_eq!(r.size.height, 200.0);
    }

    #[test]
    fn rect_contains_point_inside_bounds() {
        let r = PortableRect::new(PortablePoint::new(0.0, 0.0), PortableSize::new(100.0, 50.0));
        assert!(r.contains(PortablePoint::new(50.0, 25.0)));
        assert!(!r.contains(PortablePoint::new(-1.0, 25.0)));
        assert!(!r.contains(PortablePoint::new(50.0, 51.0)));
    }

    #[test]
    fn portable_types_are_send_sync() {
        fn assert_send_sync<T: Send + Sync>() {}
        assert_send_sync::<PortableRect>();
        assert_send_sync::<PortablePoint>();
        assert_send_sync::<PortableSize>();
    }
}
