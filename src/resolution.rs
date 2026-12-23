#[derive(Default, Clone, Copy, PartialEq)]
pub enum Resolution {
    #[default]
    Automatic,
    Hd,
    FullHd,
    Qhd,
    Uhd,
}

impl Resolution {
    fn height(self) -> Option<u32> {
        match self {
            Self::Automatic => None,
            Self::Hd => Some(720),
            Self::FullHd => Some(1080),
            Self::Qhd => Some(1440),
            Self::Uhd => Some(2160),
        }
    }

    pub fn extent(self, size: emath::Vec2, is_export: bool) -> [u32; 2] {
        let size = size.max(emath::Vec2::splat(1.));
        let target = self.height().map_or(size.y, |h| h as f32);
        let height = if is_export {
            target
        } else {
            target.min(size.y)
        };
        // Keep the camera framing on ultrawide screens and stay within a 4K history buffer.
        let aspect = size.x / size.y;
        let h = height
            .min(2160.)
            .min((3840. * 2160. / aspect).sqrt())
            .floor()
            .max(1.);
        [
            (h * aspect)
                .round()
                .clamp(1., (3840. * 2160. / h).floor().min(8192.)) as u32,
            h as u32,
        ]
    }
}
