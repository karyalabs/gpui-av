//! Reading [`MediaInfo`] from a loaded `AVPlayerItem`.

use std::time::Duration;

use gpui::size;
use gpui_av::{ColorInfo, ColorMatrix, ColorRange, MediaInfo, Rotation, TransferFunction};
use objc2::rc::Retained;
use objc2::runtime::AnyObject;
use objc2_av_foundation::{AVAssetTrack, AVMediaTypeAudio, AVMediaTypeVideo, AVPlayerItem};
use objc2_core_foundation::{CFBoolean, CFRetained, CFString, CGAffineTransform};
use objc2_core_media::{
    CMFormatDescription, CMTime, CMTimeFlags, kCMFormatDescriptionExtension_FullRangeVideo,
    kCMFormatDescriptionExtension_TransferFunction, kCMFormatDescriptionExtension_YCbCrMatrix,
    kCMFormatDescriptionTransferFunction_ITU_R_2100_HLG,
    kCMFormatDescriptionTransferFunction_SMPTE_ST_2084_PQ,
    kCMFormatDescriptionYCbCrMatrix_ITU_R_601_4, kCMFormatDescriptionYCbCrMatrix_ITU_R_709_2,
    kCMFormatDescriptionYCbCrMatrix_ITU_R_2020,
};
use objc2_foundation::NSArray;

/// What the session needs to know about the media beyond [`MediaInfo`].
pub(crate) struct Loaded {
    pub info: MediaInfo,
    /// The shortest time between two video frames, for counting drops
    /// where the track has no sample cursors.
    pub frame_duration: Option<Duration>,
    /// The video track, when it can list its samples (local files can),
    /// so drops are counted against the frames that really exist.
    pub sample_track: Option<Retained<AVAssetTrack>>,
    /// A track this Mac has no decoder for, by its codec's four-character
    /// code. AVPlayer plays such a track as nothing instead of failing.
    pub undecodable: Option<String>,
}

/// A finite, non-negative `CMTime` as a `Duration`.
pub(crate) fn duration(time: CMTime) -> Option<Duration> {
    let flags = time.flags;
    if !flags.contains(CMTimeFlags::Valid)
        || flags.intersects(
            CMTimeFlags::Indefinite | CMTimeFlags::PositiveInfinity | CMTimeFlags::NegativeInfinity,
        )
        || time.timescale <= 0
    {
        return None;
    }
    let seconds = time.value as f64 / f64::from(time.timescale);
    (seconds.is_finite() && seconds >= 0.0).then(|| Duration::from_secs_f64(seconds))
}

/// Reads the media's properties. Call once the item is ready to play, when
/// AVFoundation has loaded the tracks, so nothing here blocks.
pub(crate) fn read(item: &AVPlayerItem, audio_only: bool) -> Loaded {
    // SAFETY: plain property reads on a live item and its asset.
    let (item_duration, mut tracks) = unsafe { (item.duration(), item.asset().tracks()) };
    if tracks.is_empty() {
        // An HLS asset lists no tracks; its item's tracks know theirs.
        // SAFETY: property reads on a ready item and its tracks.
        tracks = unsafe {
            let from_item: Vec<_> = item
                .tracks()
                .iter()
                .filter_map(|track| track.assetTrack())
                .collect();
            NSArray::from_retained_slice(&from_item)
        };
    }
    let mut info = MediaInfo {
        duration: duration(item_duration),
        ..MediaInfo::default()
    };
    let mut has_audio = false;
    let mut frame_duration = None;
    let mut sample_track = None;
    let mut undecodable = None;
    // SAFETY: constant NSStrings exported by AVFoundation.
    let (video, audio) = unsafe { (AVMediaTypeVideo, AVMediaTypeAudio) };
    for track in tracks.iter() {
        // SAFETY: property reads on a loaded track.
        let (media_type, enabled) = unsafe { (track.mediaType(), track.isEnabled()) };
        if !enabled || (audio_only && !audio.is_some_and(|audio| *media_type == *audio)) {
            continue;
        }
        // SAFETY: a property read on a loaded track.
        if undecodable.is_none() && !unsafe { track.isDecodable() } {
            undecodable = Some(codec_name(&track));
        }
        if audio.is_some_and(|audio| *media_type == *audio) {
            has_audio = true;
        } else if video.is_some_and(|video| *media_type == *video) && !info.has_video {
            info.has_video = true;
            read_video(&track, &mut info);
            // SAFETY: a property read on a loaded track.
            frame_duration =
                duration(unsafe { track.minFrameDuration() }).filter(|frame| !frame.is_zero());
            // SAFETY: a property read on a loaded track.
            if unsafe { track.canProvideSampleCursors() } {
                sample_track = Some(track.clone());
            }
        }
    }
    info.has_audio = Some(has_audio);
    Loaded {
        info,
        frame_duration,
        sample_track,
        undecodable,
    }
}

/// Fills what AVFoundation left unknown from what was read from the file
/// before it was handed over (by the remuxer, for Matroska and WebM).
pub(crate) fn fill_from(info: &mut MediaInfo, hint: &MediaInfo) {
    info.duration = info.duration.or(hint.duration);
    info.natural_size = info.natural_size.or(hint.natural_size);
    info.has_video |= hint.has_video;
    if info.has_audio != Some(true) {
        info.has_audio = hint.has_audio.or(info.has_audio);
    }
    let color = &mut info.color;
    color.range = color.range.or(hint.color.range);
    color.matrix = color.matrix.or(hint.color.matrix);
    color.transfer = color.transfer.or(hint.color.transfer);
}

/// The track's codec as its four-character code, such as `avc1`.
fn codec_name(track: &AVAssetTrack) -> String {
    // SAFETY: a property read on a loaded track; the array holds
    // CMFormatDescriptions.
    let code = unsafe {
        track.formatDescriptions().firstObject().map(|description| {
            let description: &CMFormatDescription =
                &*(&*description as *const AnyObject).cast::<CMFormatDescription>();
            description.media_sub_type()
        })
    };
    match code {
        Some(code) => String::from_utf8_lossy(&code.to_be_bytes()).into_owned(),
        None => "unknown".to_string(),
    }
}

fn read_video(track: &AVAssetTrack, info: &mut MediaInfo) {
    // SAFETY: property reads on a loaded track.
    let (natural, transform) = unsafe { (track.naturalSize(), track.preferredTransform()) };
    let rotation = rotation(transform);
    info.rotation = Some(rotation);
    let (width, height) = (natural.width.round().abs(), natural.height.round().abs());
    if width > 0.0 && height > 0.0 {
        let (width, height) = (width as u32, height as u32);
        info.natural_size = Some(match rotation {
            Rotation::Cw90 | Rotation::Cw270 => size(height, width),
            _ => size(width, height),
        });
    }
    // SAFETY: a property read on a loaded track.
    let descriptions = unsafe { track.formatDescriptions() };
    if let Some(first) = descriptions.firstObject() {
        info.color = color(&first);
    }
}

/// The rotation in a track's transform. Transforms that are not quarter
/// turns (mirroring, shear) report no rotation.
fn rotation(transform: CGAffineTransform) -> Rotation {
    let degrees = transform.b.atan2(transform.a).to_degrees();
    let quarter = ((degrees / 90.0).round() as i64).rem_euclid(4);
    match quarter {
        1 => Rotation::Cw90,
        2 => Rotation::Cw180,
        3 => Rotation::Cw270,
        _ => Rotation::None,
    }
}

/// The colour range, matrix and transfer function the format description
/// states. A field the container leaves out stays `None`.
fn color(description: &AnyObject) -> ColorInfo {
    // SAFETY: AVAssetTrack.formatDescriptions holds CMFormatDescriptions,
    // which are toll-free bridged CF objects.
    let description: &CMFormatDescription =
        unsafe { &*(description as *const AnyObject).cast::<CMFormatDescription>() };
    // SAFETY: constant CFString keys, read from a live format description.
    let (range, matrix, transfer) = unsafe {
        (
            description.extension(kCMFormatDescriptionExtension_FullRangeVideo),
            description.extension(kCMFormatDescriptionExtension_YCbCrMatrix),
            description.extension(kCMFormatDescriptionExtension_TransferFunction),
        )
    };
    let range = range
        .and_then(|value| value.downcast::<CFBoolean>().ok())
        .map(|full| {
            if full.as_bool() {
                ColorRange::Full
            } else {
                ColorRange::Limited
            }
        });
    let matrix = matrix
        .and_then(|value| value.downcast::<CFString>().ok())
        .and_then(|name| matrix_named(&name));
    let transfer = transfer
        .and_then(|value| value.downcast::<CFString>().ok())
        .map(|name| transfer_named(&name));
    ColorInfo {
        range,
        matrix,
        transfer,
    }
}

/// PQ and HLG by name; any other curve the file states is standard range.
fn transfer_named(name: &CFString) -> TransferFunction {
    // SAFETY: constant CFStrings exported by CoreMedia.
    let (pq, hlg) = unsafe {
        (
            kCMFormatDescriptionTransferFunction_SMPTE_ST_2084_PQ,
            kCMFormatDescriptionTransferFunction_ITU_R_2100_HLG,
        )
    };
    if *name == *pq {
        TransferFunction::Pq
    } else if *name == *hlg {
        TransferFunction::Hlg
    } else {
        TransferFunction::Sdr
    }
}

fn matrix_named(name: &CFRetained<CFString>) -> Option<ColorMatrix> {
    // SAFETY: constant CFStrings exported by CoreMedia.
    let known = unsafe {
        [
            (
                kCMFormatDescriptionYCbCrMatrix_ITU_R_709_2,
                ColorMatrix::Bt709,
            ),
            (
                kCMFormatDescriptionYCbCrMatrix_ITU_R_601_4,
                ColorMatrix::Bt601,
            ),
            (
                kCMFormatDescriptionYCbCrMatrix_ITU_R_2020,
                ColorMatrix::Bt2020,
            ),
        ]
    };
    known
        .into_iter()
        .find(|(constant, _)| **name == **constant)
        .map(|(_, matrix)| matrix)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn transfer_functions_map_by_name() {
        // SAFETY: constant CFStrings exported by CoreMedia.
        let (pq, hlg) = unsafe {
            (
                kCMFormatDescriptionTransferFunction_SMPTE_ST_2084_PQ,
                kCMFormatDescriptionTransferFunction_ITU_R_2100_HLG,
            )
        };
        assert_eq!(transfer_named(pq), TransferFunction::Pq);
        assert_eq!(transfer_named(hlg), TransferFunction::Hlg);
        assert_eq!(
            transfer_named(&CFString::from_static_str("ITU_R_709_2")),
            TransferFunction::Sdr
        );
        assert!(transfer_named(pq).is_hdr());
        assert!(!transfer_named(&CFString::from_static_str("sRGB")).is_hdr());
    }

    fn turn(degrees: f64) -> CGAffineTransform {
        let radians = degrees.to_radians();
        CGAffineTransform {
            a: radians.cos(),
            b: radians.sin(),
            c: -radians.sin(),
            d: radians.cos(),
            tx: 0.0,
            ty: 0.0,
        }
    }

    #[test]
    fn quarter_turns_map_to_rotations() {
        assert_eq!(rotation(turn(0.0)), Rotation::None);
        assert_eq!(rotation(turn(90.0)), Rotation::Cw90);
        assert_eq!(rotation(turn(180.0)), Rotation::Cw180);
        assert_eq!(rotation(turn(-90.0)), Rotation::Cw270);
    }

    #[test]
    fn invalid_times_have_no_duration() {
        let time = CMTime {
            value: 0,
            timescale: 0,
            flags: CMTimeFlags::empty(),
            epoch: 0,
        };
        assert_eq!(duration(time), None);
        let time = CMTime {
            value: 3,
            timescale: 2,
            flags: CMTimeFlags::Valid,
            epoch: 0,
        };
        assert_eq!(duration(time), Some(Duration::from_millis(1500)));
    }
}
