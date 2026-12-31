// rastro-mac-helper: macOS platform adapter for RASTRO.
//
// A small CLI that wraps Apple frameworks the Rust core can't reach comfortably:
//   * ImageCaptureCore, to read an iPhone over USB (PTP) without iCloud or Photos.app.
//   * ImageIO, to decode HEIC/RAW/JPEG into sRGB JPEG derivatives.
//   * Core Image, to render edited posts from originals.
//
// Every command writes one JSON object per line to stdout. Diagnostics go to stderr.
// The helper is strictly read-only towards the device: it never deletes, renames or
// modifies anything on it.

import CoreGraphics
import CoreImage
import CoreImage.CIFilterBuiltins
import CryptoKit
import Foundation
import ImageCaptureCore
import ImageIO
import UniformTypeIdentifiers

// MARK: - Output

enum Output {
    private static let lock = NSLock()

    /// Writes one JSON line to stdout with a `type` discriminator.
    static func emit(_ type: String, _ fields: [String: Any] = [:]) {
        var object = fields
        object["type"] = type
        guard JSONSerialization.isValidJSONObject(object),
            let data = try? JSONSerialization.data(
                withJSONObject: object, options: [.sortedKeys, .withoutEscapingSlashes])
        else {
            log("dropping non-serializable \(type) record")
            return
        }
        lock.lock()
        defer { lock.unlock() }
        FileHandle.standardOutput.write(data)
        FileHandle.standardOutput.write(Data([0x0A]))
    }

    static func log(_ message: String) {
        FileHandle.standardError.write(Data("rastro-mac-helper: \(message)\n".utf8))
    }

    static func fail(_ code: String, _ message: String) -> Never {
        emit("error", ["code": code, "message": message])
        exit(1)
    }
}

// MARK: - Arguments

struct Arguments {
    let command: String
    private var options: [String: String] = [:]
    private var flags: Set<String> = []

    init(_ argv: [String]) {
        command = argv.dropFirst().first ?? "help"
        var iterator = argv.dropFirst(2).makeIterator()
        var pendingKey: String?
        while let token = iterator.next() {
            if token.hasPrefix("--") {
                if let key = pendingKey { flags.insert(key) }
                pendingKey = String(token.dropFirst(2))
            } else if let key = pendingKey {
                options[key] = token
                pendingKey = nil
            }
        }
        if let key = pendingKey { flags.insert(key) }
    }

    func string(_ key: String) -> String? { options[key] }
    func int(_ key: String, default value: Int) -> Int { options[key].flatMap(Int.init) ?? value }
    func flag(_ key: String) -> Bool { flags.contains(key) }

    func date(_ key: String) -> Date? {
        guard let raw = options[key] else { return nil }
        let formatter = DateFormatter()
        formatter.locale = Locale(identifier: "en_US_POSIX")
        formatter.timeZone = .current
        formatter.dateFormat = "yyyy-MM-dd"
        guard let date = formatter.date(from: raw) else {
            Output.fail("bad_argument", "--\(key) must be YYYY-MM-DD, got \(raw)")
        }
        return date
    }
}

let isoFormatter: ISO8601DateFormatter = {
    let formatter = ISO8601DateFormatter()
    formatter.formatOptions = [.withInternetDateTime]
    formatter.timeZone = .current
    return formatter
}()

func iso(_ date: Date?) -> Any { date.map { isoFormatter.string(from: $0) } ?? NSNull() }

/// Runs `work` over `items` with at most `concurrency` in flight. Must be called on the main
/// queue; `work` may call its completion from any queue.
func runPool<T>(
    _ items: [T], concurrency: Int,
    work: @escaping (T, @escaping () -> Void) -> Void,
    completion: @escaping () -> Void
) {
    guard !items.isEmpty else { return completion() }
    var nextIndex = 0
    var active = 0
    var finished = 0
    func pump() {
        while active < concurrency && nextIndex < items.count {
            let item = items[nextIndex]
            nextIndex += 1
            active += 1
            work(item) {
                DispatchQueue.main.async {
                    active -= 1
                    finished += 1
                    if finished == items.count { completion() } else { pump() }
                }
            }
        }
    }
    pump()
}

// MARK: - Camera items

extension ICCameraItem {
    /// Folder path inside the device, e.g. `DCIM/100APPLE/IMG_0001.HEIC`.
    var devicePath: String {
        var components = [name ?? "?"]
        var folder = parentFolder
        while let current = folder {
            if let folderName = current.name { components.insert(folderName, at: 0) }
            folder = current.parentFolder
        }
        return components.joined(separator: "/")
    }
}

extension ICCameraFile {
    /// Identifier that is stable across sessions as long as the device keeps the file.
    var stableID: String { "\(devicePath)|\(fileSize)" }

    var captureDate: Date? { exifCreationDate ?? creationDate ?? fileCreationDate }

    var kind: String {
        guard let uti, let type = UTType(uti) else { return "other" }
        if type.conforms(to: .image) { return "photo" }
        if type.conforms(to: .movie) || type.conforms(to: .audiovisualContent) { return "video" }
        return "other"
    }

    var record: [String: Any] {
        var fields: [String: Any] = [
            "id": stableID,
            "name": name ?? NSNull(),
            "path": devicePath,
            "uti": uti ?? NSNull(),
            "kind": kind,
            "size": fileSize,
            "width": width,
            "height": height,
            "orientation": orientation.rawValue,
            "captured_at": iso(captureDate),
            "exif_created_at": iso(exifCreationDate),
            "file_created_at": iso(fileCreationDate),
        ]
        if kind == "video" { fields["duration"] = duration }
        if let originatingAssetID { fields["asset_id"] = originatingAssetID }
        if let groupUUID { fields["group_uuid"] = groupUUID }
        if let relatedUUID { fields["related_uuid"] = relatedUUID }
        if let burstUUID {
            fields["burst_uuid"] = burstUUID
            fields["burst_picked"] = burstPicked
            fields["burst_favorite"] = burstFavorite
        }
        if highFramerate { fields["high_framerate"] = true }
        if timeLapse { fields["time_lapse"] = true }
        if let sidecarFiles, !sidecarFiles.isEmpty { fields["sidecars"] = sidecarFiles.count }
        return fields
    }
}

/// Pulls the handful of metadata fields the core needs out of an ImageIO-style dictionary.
func summarize(metadata: [AnyHashable: Any]) -> [String: Any] {
    var out: [String: Any] = [:]
    let tiffOrientation = (metadata["{TIFF}"] as? [String: Any])?["Orientation"] as? Int
    if let orientation = metadata["Orientation"] as? Int ?? tiffOrientation {
        out["orientation"] = orientation
    }
    if let gps = metadata["{GPS}"] as? [String: Any],
        var latitude = gps["Latitude"] as? Double,
        var longitude = gps["Longitude"] as? Double
    {
        if (gps["LatitudeRef"] as? String) == "S" { latitude = -latitude }
        if (gps["LongitudeRef"] as? String) == "W" { longitude = -longitude }
        out["lat"] = latitude
        out["lon"] = longitude
        if let altitude = gps["Altitude"] as? Double { out["alt"] = altitude }
    }
    if let exif = metadata["{Exif}"] as? [String: Any] {
        if let original = exif["DateTimeOriginal"] as? String {
            out["exif_datetime_original"] = original
        }
        if let offset = exif["OffsetTimeOriginal"] as? String { out["exif_offset"] = offset }
        if let subsec = exif["SubsecTimeOriginal"] as? String { out["exif_subsec"] = subsec }
        if let lens = exif["LensModel"] as? String { out["lens"] = lens }
    }
    if let tiff = metadata["{TIFF}"] as? [String: Any] {
        if let make = tiff["Make"] as? String { out["make"] = make }
        if let model = tiff["Model"] as? String { out["model"] = model }
    }
    return out
}

func shortHash(_ string: String) -> String {
    SHA256.hash(data: Data(string.utf8)).prefix(12).map { String(format: "%02x", $0) }.joined()
}

// MARK: - Device session

/// Finds the first local camera-class device (an iPhone shows up as one), opens a session and
/// hands over the complete content catalog.
final class DeviceSession: NSObject, ICDeviceBrowserDelegate, ICCameraDeviceDelegate {
    private let browser = ICDeviceBrowser()
    private var camera: ICCameraDevice?
    private var onReady: ((ICCameraDevice) -> Void)?
    private var catalogDelivered = false
    private var progressTimer: Timer?
    private var unlockDeadline = Date.distantFuture

    /// - Parameters:
    ///   - timeout: how long to wait for a device to show up.
    ///   - unlockTimeout: how long to keep retrying while the device is locked or untrusted.
    func start(
        timeout: TimeInterval, unlockTimeout: TimeInterval = 120,
        onReady: @escaping (ICCameraDevice) -> Void
    ) {
        self.onReady = onReady
        unlockDeadline = Date().addingTimeInterval(timeout + unlockTimeout)
        browser.delegate = self
        browser.browsedDeviceTypeMask = ICDeviceTypeMask(
            rawValue: ICDeviceTypeMask.camera.rawValue | ICDeviceLocationTypeMask.local.rawValue)!
        browser.start()
        Output.emit("status", ["stage": "searching", "message": "Looking for a connected iPhone"])
        DispatchQueue.main.asyncAfter(deadline: .now() + timeout) { [weak self] in
            guard let self, self.camera == nil else { return }
            Output.fail(
                "no_device",
                "No iPhone found. Connect it with a cable, unlock it and tap Trust if asked.")
        }
    }

    // ICDeviceBrowserDelegate

    func deviceBrowser(_ browser: ICDeviceBrowser, didAdd device: ICDevice, moreComing: Bool) {
        guard camera == nil, let candidate = device as? ICCameraDevice else { return }
        camera = candidate
        candidate.delegate = self
        Output.emit(
            "device",
            [
                "name": candidate.name ?? "Unknown device",
                "product_kind": candidate.productKind ?? NSNull(),
                "device_id": candidate.persistentIDString ?? NSNull(),
                "transport": candidate.transportType ?? NSNull(),
            ])
        Output.emit("status", ["stage": "opening", "message": "Opening a session with the device"])
        candidate.requestOpenSession()
    }

    func deviceBrowser(_ browser: ICDeviceBrowser, didRemove device: ICDevice, moreGoing: Bool) {
        if device === camera { Output.fail("device_removed", "The iPhone was disconnected.") }
    }

    // ICDeviceDelegate

    func didRemove(_ device: ICDevice) {
        Output.fail("device_removed", "The iPhone was disconnected.")
    }

    func device(_ device: ICDevice, didOpenSessionWithError error: Error?) {
        if let error {
            // A locked or not-yet-trusted iPhone refuses the session. Keep asking until the user
            // unlocks it or the deadline passes.
            guard Date() < unlockDeadline else {
                Output.fail(
                    "session_failed", "Couldn't open the device: \(error.localizedDescription)")
            }
            reportLocked()
            DispatchQueue.main.asyncAfter(deadline: .now() + 3) { device.requestOpenSession() }
            return
        }
        guard let camera else { return }
        if camera.isAccessRestrictedAppleDevice { reportLocked() }
        Output.emit("status", ["stage": "cataloging", "message": "Reading the photo catalog"])
        progressTimer = Timer.scheduledTimer(withTimeInterval: 2, repeats: true) { [weak self] _ in
            guard let self, let camera = self.camera, !self.catalogDelivered else { return }
            Output.emit(
                "progress",
                [
                    "stage": "cataloging",
                    "percent": camera.contentCatalogPercentCompleted,
                    "items": camera.mediaFiles?.count ?? 0,
                ])
        }
    }

    func device(_ device: ICDevice, didCloseSessionWithError error: Error?) {}

    // ICCameraDeviceDelegate

    func deviceDidBecomeReady(withCompleteContentCatalog device: ICCameraDevice) {
        guard !catalogDelivered else { return }
        catalogDelivered = true
        progressTimer?.invalidate()
        onReady?(device)
    }

    func cameraDeviceDidEnableAccessRestriction(_ device: ICDevice) { reportLocked() }

    func cameraDeviceDidRemoveAccessRestriction(_ device: ICDevice) {
        Output.emit(
            "status", ["stage": "cataloging", "message": "Device unlocked, reading the catalog"])
    }

    func cameraDevice(_ camera: ICCameraDevice, didAdd items: [ICCameraItem]) {}
    func cameraDevice(_ camera: ICCameraDevice, didRemove items: [ICCameraItem]) {}
    func cameraDevice(_ camera: ICCameraDevice, didRenameItems items: [ICCameraItem]) {}
    func cameraDevice(
        _ camera: ICCameraDevice, didReceiveThumbnail thumbnail: CGImage?, for item: ICCameraItem,
        error: Error?
    ) {}
    func cameraDevice(
        _ camera: ICCameraDevice, didReceiveMetadata metadata: [AnyHashable: Any]?,
        for item: ICCameraItem, error: Error?
    ) {}
    func cameraDeviceDidChangeCapability(_ camera: ICCameraDevice) {}
    func cameraDevice(_ camera: ICCameraDevice, didReceivePTPEvent eventData: Data) {}

    private var lastLockedReport = Date.distantPast

    private func reportLocked() {
        guard Date().timeIntervalSince(lastLockedReport) > 10 else { return }
        lastLockedReport = Date()
        Output.emit(
            "status",
            [
                "stage": "locked",
                "message": "Unlock your iPhone and tap Trust to allow access to photos and videos.",
            ])
    }
}

// MARK: - Commands

/// Lists the device's media, optionally fetching thumbnails and metadata for each file.
func scan(_ args: Arguments, session: DeviceSession) {
    let from = args.date("from") ?? .distantPast
    let to = args.date("to") ?? .distantFuture
    let thumbsDir = args.string("thumbs").map { URL(fileURLWithPath: $0, isDirectory: true) }
    let thumbSize = args.int("thumb-size", default: 512)
    let wantMetadata = args.flag("metadata")
    let limit = args.int("limit", default: 0)
    let concurrency = max(1, args.int("concurrency", default: 6))

    if let thumbsDir {
        do {
            try FileManager.default.createDirectory(
                at: thumbsDir, withIntermediateDirectories: true)
        } catch {
            Output.fail("io", "Can't create \(thumbsDir.path): \(error.localizedDescription)")
        }
    }

    session.start(timeout: args.int("timeout", default: 30).toInterval) { camera in
        let files = (camera.mediaFiles ?? []).compactMap { $0 as? ICCameraFile }
        var perMonth: [String: Int] = [:]
        var undated = 0
        var selected: [ICCameraFile] = []
        let monthFormatter = DateFormatter()
        monthFormatter.dateFormat = "yyyy-MM"
        for file in files {
            guard let date = file.captureDate else {
                undated += 1
                continue
            }
            perMonth[monthFormatter.string(from: date), default: 0] += 1
            if date >= from && date < to { selected.append(file) }
        }
        selected.sort { ($0.captureDate ?? .distantPast) < ($1.captureDate ?? .distantPast) }
        if limit > 0 && selected.count > limit {
            // Spread a limited sample across the whole range instead of taking the first N.
            let stride = Double(selected.count) / Double(limit)
            selected = (0..<limit).map { selected[Int(Double($0) * stride)] }
        }

        Output.emit(
            "catalog",
            [
                "total": files.count,
                "selected": selected.count,
                "undated": undated,
                "per_month": perMonth,
                "icloud_photos": camera.iCloudPhotosEnabled,
            ])

        guard thumbsDir != nil || wantMetadata else {
            selected.forEach { Output.emit("item", $0.record) }
            Output.emit("done", ["items": selected.count])
            exit(0)
        }

        var completed = 0
        let started = Date()
        runPool(
            selected, concurrency: concurrency,
            work: { file, finish in
                // Metadata, then the thumbnail. Note that `file.orientation` reads 1 until metadata
                // has loaded, so it is never used to rotate anything.
                var record = file.record
                func emit() {
                    Output.emit("item", record)
                    DispatchQueue.main.async { completed += 1 }
                    finish()
                }
                func fetchThumbnail() {
                    guard let thumbsDir else { return emit() }
                    let options: [ICCameraItemThumbnailOption: Any] = [
                        .imageSourceThumbnailMaxPixelSize: thumbSize
                    ]
                    file.requestThumbnailData(options: options) { data, error in
                        if let data, error == nil {
                            let url = thumbsDir.appendingPathComponent(
                                "\(shortHash(file.stableID)).jpg")
                            do {
                                try writeThumbnail(
                                    data, to: url, expectPortrait: file.height > file.width)
                                record["thumb"] = url.path
                            } catch {
                                record["thumb_error"] = error.localizedDescription
                            }
                        } else {
                            record["thumb_error"] = error?.localizedDescription ?? "no data"
                        }
                        emit()
                    }
                }

                guard wantMetadata else { return fetchThumbnail() }
                file.requestMetadataDictionary(options: nil) { metadata, error in
                    if let metadata, error == nil {
                        record["meta"] = summarize(metadata: metadata)
                    } else {
                        record["meta_error"] = error?.localizedDescription ?? "no metadata"
                    }
                    fetchThumbnail()
                }
            },
            completion: {
                Output.emit(
                    "done",
                    [
                        "items": selected.count,
                        "seconds": Date().timeIntervalSince(started),
                    ])
                exit(0)
            })

        Timer.scheduledTimer(withTimeInterval: 2, repeats: true) { _ in
            Output.emit(
                "progress", ["stage": "scanning", "done": completed, "total": selected.count])
        }
    }
}

/// Downloads originals by ID. Reads `<id>\t<file name>` lines (file name optional) from --ids.
/// Existing files are never overwritten.
func download(_ args: Arguments, session: DeviceSession) {
    guard let idsPath = args.string("ids"), let destPath = args.string("dest") else {
        Output.fail("bad_argument", "download needs --ids FILE and --dest DIR")
    }
    let dest = URL(fileURLWithPath: destPath, isDirectory: true)
    let concurrency = max(1, args.int("concurrency", default: 3))
    guard let contents = try? String(contentsOfFile: idsPath, encoding: .utf8) else {
        Output.fail("io", "Can't read \(idsPath)")
    }
    let requests: [(id: String, saveAs: String?)] = contents.split(separator: "\n").compactMap {
        let columns = $0.split(separator: "\t", maxSplits: 1).map(String.init)
        guard let id = columns.first, !id.isEmpty else { return nil }
        return (id, columns.count > 1 && !columns[1].isEmpty ? columns[1] : nil)
    }
    do {
        try FileManager.default.createDirectory(at: dest, withIntermediateDirectories: true)
    } catch {
        Output.fail("io", "Can't create \(dest.path): \(error.localizedDescription)")
    }

    session.start(timeout: args.int("timeout", default: 30).toInterval) { camera in
        let files = (camera.mediaFiles ?? []).compactMap { $0 as? ICCameraFile }
        let byID = Dictionary(
            files.map { ($0.stableID, $0) }, uniquingKeysWith: { first, _ in first })
        var jobs: [(id: String, file: ICCameraFile, saveAs: String)] = []
        for request in requests {
            guard let file = byID[request.id] else {
                Output.emit("missing", ["id": request.id])
                continue
            }
            let saveAs = request.saveAs ?? file.name ?? "\(shortHash(request.id))"
            jobs.append((request.id, file, saveAs))
        }
        Output.emit(
            "status", ["stage": "downloading", "message": "Downloading \(jobs.count) originals"])

        var downloaded = 0
        var bytes: Int64 = 0
        let started = Date()
        runPool(
            jobs, concurrency: concurrency,
            work: { job, finish in
                let target = dest.appendingPathComponent(job.saveAs)
                if let size = (try? FileManager.default.attributesOfItem(atPath: target.path))?[
                    .size] as? Int64,
                    size == job.file.fileSize
                {
                    Output.emit(
                        "downloaded",
                        ["id": job.id, "path": target.path, "size": size, "skipped": true])
                    return finish()
                }
                let options: [ICDownloadOption: Any] = [
                    .downloadsDirectoryURL: dest,
                    .saveAsFilename: job.saveAs,
                    .overwrite: false,
                ]
                job.file.requestDownload(options: options) { filename, error in
                    if let error {
                        Output.emit(
                            "download_error", ["id": job.id, "message": error.localizedDescription])
                    } else {
                        let path = dest.appendingPathComponent(filename ?? job.saveAs).path
                        Output.emit(
                            "downloaded", ["id": job.id, "path": path, "size": job.file.fileSize])
                        DispatchQueue.main.async {
                            downloaded += 1
                            bytes += job.file.fileSize
                        }
                    }
                    finish()
                }
            },
            completion: {
                Output.emit(
                    "done",
                    [
                        "downloaded": downloaded,
                        "bytes": bytes,
                        "seconds": Date().timeIntervalSince(started),
                    ])
                exit(0)
            })
    }
}

/// Decodes any ImageIO-readable image into an upright sRGB JPEG with no metadata.
func decode(_ args: Arguments) -> Never {
    guard let input = args.string("in"), let output = args.string("out") else {
        Output.fail("bad_argument", "decode needs --in FILE and --out FILE")
    }
    let maxPixels = args.int("max", default: 0)
    let quality = Double(args.int("quality", default: 92)) / 100
    guard let source = CGImageSourceCreateWithURL(URL(fileURLWithPath: input) as CFURL, nil) else {
        Output.fail("decode_failed", "ImageIO can't open \(input)")
    }
    let properties = CGImageSourceCopyPropertiesAtIndex(source, 0, nil) as? [CFString: Any] ?? [:]
    let width = properties[kCGImagePropertyPixelWidth] as? Int ?? 0
    let height = properties[kCGImagePropertyPixelHeight] as? Int ?? 0
    let fullSize = max(width, height)
    let target = maxPixels > 0 ? min(maxPixels, fullSize) : fullSize
    let options: [CFString: Any] = [
        kCGImageSourceCreateThumbnailFromImageAlways: true,
        kCGImageSourceCreateThumbnailWithTransform: true,
        kCGImageSourceThumbnailMaxPixelSize: target,
        kCGImageSourceShouldCacheImmediately: true,
    ]
    guard let image = CGImageSourceCreateThumbnailAtIndex(source, 0, options as CFDictionary),
        let srgb = convertToSRGB(image)
    else {
        Output.fail("decode_failed", "ImageIO can't decode \(input)")
    }
    do {
        try encodeJPEG(srgb, to: URL(fileURLWithPath: output), quality: quality)
    } catch {
        Output.fail("io", error.localizedDescription)
    }
    Output.emit("decoded", ["out": output, "width": srgb.width, "height": srgb.height])
    exit(0)
}

/// Parses `count` comma-separated numbers.
func numbers(_ raw: String?, count: Int) -> [Double]? {
    guard let raw else { return nil }
    let values = raw.split(separator: ",").compactMap {
        Double($0.trimmingCharacters(in: .whitespaces))
    }
    return values.count == count && values.allSatisfy(\.isFinite) ? values : nil
}

/// Renders an edited post: upright, cropped, color-adjusted and scaled to an exact size, as an
/// sRGB JPEG with no metadata. The core decides the crop and the color matrix; this only
/// applies them.
///
/// --crop x,y,w,h is a fraction of the upright image, from its top-left corner. Without it, the
/// largest centered rectangle with the output's aspect ratio is used.
/// --matrix is 12 numbers, one row per output channel: red, green and blue coefficients, then
/// an offset. It applies to sRGB-encoded values, like SVG's feColorMatrix in the sRGB space,
/// so the app can preview it exactly.
func render(_ args: Arguments) -> Never {
    guard let input = args.string("in"), let output = args.string("out") else {
        Output.fail("bad_argument", "render needs --in FILE and --out FILE")
    }
    guard
        let size = numbers(args.string("size")?.replacingOccurrences(of: "x", with: ","), count: 2),
        size[0] >= 1, size[1] >= 1
    else {
        Output.fail("bad_argument", "render needs --size WIDTHxHEIGHT")
    }
    let crop = numbers(args.string("crop"), count: 4)
    if args.string("crop") != nil, crop == nil {
        Output.fail("bad_argument", "--crop must be x,y,w,h")
    }
    let matrix = numbers(args.string("matrix"), count: 12)
    if args.string("matrix") != nil, matrix == nil {
        Output.fail("bad_argument", "--matrix must be 12 numbers")
    }
    let quality = Double(args.int("quality", default: 90)) / 100
    let (width, height) = (size[0].rounded(), size[1].rounded())

    guard
        let image = CIImage(
            contentsOf: URL(fileURLWithPath: input), options: [.applyOrientationProperty: true])
    else {
        Output.fail("decode_failed", "Core Image can't open \(input)")
    }
    let extent = image.extent
    var rect: CGRect
    if let crop {
        // Core Image's origin is bottom-left.
        rect = CGRect(
            x: extent.minX + crop[0] * extent.width,
            y: extent.minY + (1 - crop[1] - crop[3]) * extent.height,
            width: crop[2] * extent.width, height: crop[3] * extent.height)
    } else {
        let aspect = width / height
        let w = min(extent.width, extent.height * aspect)
        let h = w / aspect
        rect = CGRect(x: extent.midX - w / 2, y: extent.midY - h / 2, width: w, height: h)
    }
    rect = rect.intersection(extent)
    guard !rect.isNull, rect.width >= 1, rect.height >= 1 else {
        Output.fail("bad_argument", "--crop falls outside the image")
    }

    // Clamp before scaling so Lanczos doesn't pull transparent pixels in at the edges.
    var edited = image.cropped(to: rect)
        .transformed(by: CGAffineTransform(translationX: -rect.minX, y: -rect.minY))
        .clampedToExtent()
    let scale = CIFilter.lanczosScaleTransform()
    scale.inputImage = edited
    scale.scale = Float(height / rect.height)
    scale.aspectRatio = Float((width / rect.width) / (height / rect.height))
    edited = scale.outputImage ?? edited

    if let m = matrix {
        let encode = CIFilter.linearToSRGBToneCurve()
        encode.inputImage = edited
        let color = CIFilter.colorMatrix()
        color.inputImage = encode.outputImage
        color.rVector = CIVector(x: m[0], y: m[1], z: m[2], w: 0)
        color.gVector = CIVector(x: m[4], y: m[5], z: m[6], w: 0)
        color.bVector = CIVector(x: m[8], y: m[9], z: m[10], w: 0)
        color.aVector = CIVector(x: 0, y: 0, z: 0, w: 1)
        color.biasVector = CIVector(x: m[3], y: m[7], z: m[11], w: 0)
        let decode = CIFilter.sRGBToneCurveToLinear()
        decode.inputImage = color.outputImage
        edited = decode.outputImage ?? edited
    }

    let bounds = CGRect(x: 0, y: 0, width: width, height: height)
    guard let srgb = CGColorSpace(name: CGColorSpace.sRGB),
        let pixels = CIContext().createCGImage(
            edited.cropped(to: bounds), from: bounds, format: .RGBA8, colorSpace: srgb),
        let opaque = convertToSRGB(pixels)
    else {
        Output.fail("render_failed", "Core Image can't render \(input)")
    }
    do {
        try encodeJPEG(opaque, to: URL(fileURLWithPath: output), quality: quality)
    } catch {
        Output.fail("io", error.localizedDescription)
    }
    Output.emit("rendered", ["out": output, "width": opaque.width, "height": opaque.height])
    exit(0)
}

/// Prints the metadata ImageIO sees in a local image file. Used by tests to prove that
/// derivatives carry no location or capture metadata.
func inspect(_ args: Arguments) -> Never {
    guard let input = args.string("in") else {
        Output.fail("bad_argument", "inspect needs --in FILE")
    }
    guard let source = CGImageSourceCreateWithURL(URL(fileURLWithPath: input) as CFURL, nil),
        let properties = CGImageSourceCopyPropertiesAtIndex(source, 0, nil) as? [AnyHashable: Any]
    else {
        Output.fail("decode_failed", "ImageIO can't open \(input)")
    }
    let exif = properties[kCGImagePropertyExifDictionary as String] as? [String: Any] ?? [:]
    Output.emit(
        "inspected",
        [
            "width": properties[kCGImagePropertyPixelWidth as String] as? Int ?? 0,
            "height": properties[kCGImagePropertyPixelHeight as String] as? Int ?? 0,
            "has_gps": properties[kCGImagePropertyGPSDictionary as String] != nil,
            "exif_keys": exif.keys.sorted(),
            "meta": summarize(metadata: properties),
        ])
    exit(0)
}

// MARK: - Imaging

enum ImagingError: LocalizedError {
    case unreadable, unwritable(String)
    var errorDescription: String? {
        switch self {
        case .unreadable: return "Image data couldn't be decoded"
        case .unwritable(let path): return "Couldn't write \(path)"
        }
    }
}

func convertToSRGB(_ image: CGImage) -> CGImage? {
    guard let space = CGColorSpace(name: CGColorSpace.sRGB),
        let context = CGContext(
            data: nil, width: image.width, height: image.height, bitsPerComponent: 8,
            bytesPerRow: 0, space: space,
            bitmapInfo: CGImageAlphaInfo.noneSkipLast.rawValue)
    else { return nil }
    context.interpolationQuality = .high
    context.draw(image, in: CGRect(x: 0, y: 0, width: image.width, height: image.height))
    return context.makeImage()
}

func encodeJPEG(_ image: CGImage, to url: URL, quality: Double) throws {
    guard
        let destination = CGImageDestinationCreateWithURL(
            url as CFURL, UTType.jpeg.identifier as CFString, 1, nil)
    else { throw ImagingError.unwritable(url.path) }
    let options: [CFString: Any] = [kCGImageDestinationLossyCompressionQuality: quality]
    CGImageDestinationAddImage(destination, image, options as CFDictionary)
    guard CGImageDestinationFinalize(destination) else { throw ImagingError.unwritable(url.path) }
}

/// Writes device thumbnail data as an upright sRGB JPEG.
///
/// ImageCaptureCore already renders thumbnails upright, so the original's EXIF orientation must
/// not be applied again. Only an orientation tag inside the thumbnail itself is honored, with an
/// aspect-ratio check against the original's (upright) dimensions as a safety net.
func writeThumbnail(_ data: Data, to url: URL, expectPortrait: Bool) throws {
    guard let source = CGImageSourceCreateWithData(data as CFData, nil),
        let image = CGImageSourceCreateImageAtIndex(source, 0, nil)
    else { throw ImagingError.unreadable }
    let properties = CGImageSourceCopyPropertiesAtIndex(source, 0, nil) as? [CFString: Any]
    let embedded = properties?[kCGImagePropertyOrientation] as? Int
    var effective = embedded ?? 1
    if effective == 1 && image.width != image.height
        && (image.height > image.width) != expectPortrait
    {
        effective = 6  // Portrait shot stored sideways: the most common iPhone case.
    }
    let upright = rotate(image, orientation: effective) ?? image
    try encodeJPEG(convertToSRGB(upright) ?? upright, to: url, quality: 0.85)
}

/// Applies an EXIF orientation (1–8) by drawing into a correctly sized context.
func rotate(_ image: CGImage, orientation raw: Int) -> CGImage? {
    guard raw > 1 && raw <= 8 else { return image }
    let w = CGFloat(image.width)
    let h = CGFloat(image.height)
    let swaps = raw >= 5
    let size = swaps ? CGSize(width: h, height: w) : CGSize(width: w, height: h)
    guard let space = CGColorSpace(name: CGColorSpace.sRGB),
        let context = CGContext(
            data: nil, width: Int(size.width), height: Int(size.height), bitsPerComponent: 8,
            bytesPerRow: 0, space: space, bitmapInfo: CGImageAlphaInfo.noneSkipLast.rawValue)
    else { return nil }
    // CoreGraphics' origin is bottom-left; these transforms map EXIF orientations accordingly.
    var t = CGAffineTransform.identity
    switch raw {
    case 2: t = CGAffineTransform(a: -1, b: 0, c: 0, d: 1, tx: w, ty: 0)
    case 3: t = CGAffineTransform(a: -1, b: 0, c: 0, d: -1, tx: w, ty: h)
    case 4: t = CGAffineTransform(a: 1, b: 0, c: 0, d: -1, tx: 0, ty: h)
    case 5: t = CGAffineTransform(a: 0, b: -1, c: -1, d: 0, tx: h, ty: w)
    case 6: t = CGAffineTransform(a: 0, b: -1, c: 1, d: 0, tx: 0, ty: w)
    case 7: t = CGAffineTransform(a: 0, b: 1, c: 1, d: 0, tx: 0, ty: 0)
    case 8: t = CGAffineTransform(a: 0, b: 1, c: -1, d: 0, tx: h, ty: 0)
    default: break
    }
    context.concatenate(t)
    context.draw(image, in: CGRect(x: 0, y: 0, width: w, height: h))
    return context.makeImage()
}

extension Int {
    var toInterval: TimeInterval { TimeInterval(self) }
}

// MARK: - Entry point

let usage = """
    usage: rastro-mac-helper <command> [options]

    commands:
      iphone-scan       List media on a connected iPhone.
                        --from YYYY-MM-DD --to YYYY-MM-DD  capture-date range (to is exclusive)
                        --thumbs DIR [--thumb-size 512]    also write JPEG thumbnails
                        --metadata                         also read GPS/EXIF metadata
                        --limit N                          sample N items across the range
                        --concurrency 6 --timeout 30
      iphone-download   Copy originals off the iPhone. Never deletes anything on the device.
                        --ids FILE (lines: <id>[\\t<file name>]) --dest DIR [--concurrency 3]
      decode            Decode an image into an upright sRGB JPEG without metadata.
                        --in FILE --out FILE [--max PIXELS] [--quality 92]
      render            Render an edited post as an sRGB JPEG without metadata.
                        --in FILE --out FILE --size WIDTHxHEIGHT [--crop x,y,w,h]
                        [--matrix 12 numbers] [--quality 90]
      inspect           Print the metadata ImageIO sees in a local image.
                        --in FILE
    """

let arguments = Arguments(CommandLine.arguments)
let session = DeviceSession()

switch arguments.command {
case "iphone-scan":
    scan(arguments, session: session)
case "iphone-download":
    download(arguments, session: session)
case "decode":
    decode(arguments)
case "render":
    render(arguments)
case "inspect":
    inspect(arguments)
case "help", "--help", "-h":
    print(usage)
    exit(0)
default:
    FileHandle.standardError.write(Data((usage + "\n").utf8))
    exit(2)
}

RunLoop.main.run()
