import Foundation
import Vision

struct Word: Codable {
    let text: String
    let line: Int
    let rect: [Double]
}
struct Reading: Codable {
    let text: String
    let words: [Word]
}

// One image in, recognized lines and normalized word boxes out. Keep the image and the recognized text off disk.
do {
    let image = FileHandle.standardInput.readDataToEndOfFile()
    let request = VNRecognizeTextRequest()
    request.recognitionLevel = .accurate
    request.usesLanguageCorrection = true
    if #available(macOS 13, *) {
        request.automaticallyDetectsLanguage = true
    }
    try VNImageRequestHandler(data: image, options: [:]).perform([request])
    let observations = (request.results ?? []).filter { !$0.topCandidates(1).isEmpty }
    let lines = observations.compactMap { $0.topCandidates(1).first }
    var words = [Word]()
    for (index, line) in lines.enumerated() {
        for token in line.string.split(whereSeparator: { $0.isWhitespace }) {
            let box = (try? line.boundingBox(for: token.startIndex..<token.endIndex))?.boundingBox ?? observations[index].boundingBox
            words.append(Word(text: String(token), line: index, rect: [box.minX, 1-box.maxY, box.width, box.height]))
        }
    }
    let result = Reading(text: lines.map { $0.string }.joined(separator: "\n"), words: words)
    try FileHandle.standardOutput.write(contentsOf: JSONEncoder().encode(result))
} catch {
    exit(1)
}
