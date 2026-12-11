import AVFoundation
import SwiftUI
import UIKit

struct H264VideoView: UIViewRepresentable {
    let videoLayer: AVSampleBufferDisplayLayer

    func makeUIView(context: Context) -> PlayerContainer {
        PlayerContainer(videoLayer: videoLayer)
    }

    func updateUIView(_ uiView: PlayerContainer, context: Context) {
        uiView.setNeedsLayout()
    }
}

final class PlayerContainer: UIView {
    private let videoLayer: AVSampleBufferDisplayLayer

    init(videoLayer: AVSampleBufferDisplayLayer) {
        self.videoLayer = videoLayer
        super.init(frame: .zero)
        backgroundColor = .black
        layer.addSublayer(videoLayer)
    }

    required init?(coder: NSCoder) {
        nil
    }

    override func layoutSubviews() {
        super.layoutSubviews()
        videoLayer.frame = bounds
    }
}
