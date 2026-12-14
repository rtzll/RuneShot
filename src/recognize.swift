import Foundation
import Vision

// One image in, plain UTF-8 lines out. Keep the image and the recognized text off disk.
do {
    let image = FileHandle.standardInput.readDataToEndOfFile()
    let request = VNRecognizeTextRequest()
    request.recognitionLevel = .accurate
    request.usesLanguageCorrection = true
    if #available(macOS 13, *) {
        request.automaticallyDetectsLanguage = true
    }
    try VNImageRequestHandler(data: image, options: [:]).perform([request])
    let lines = (request.results ?? []).compactMap { $0.topCandidates(1).first?.string }
    try FileHandle.standardOutput.write(contentsOf: Data(lines.joined(separator: "\n").utf8))
} catch {
    exit(1)
}
