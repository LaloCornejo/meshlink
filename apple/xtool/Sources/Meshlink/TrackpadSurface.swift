import SwiftUI
import UIKit

/// Trackpad surface with one-finger move, two-finger scroll, tap to click,
/// and long-press drag.
struct TrackpadSurface: UIViewRepresentable {
    let onMove: (CGSize, CGSize) -> Void
    let onScroll: (CGSize) -> Void
    let onClick: (UInt8) -> Void
    let onDragStart: () -> Void
    let onDragEnd: () -> Void
    var onPinch: (CGFloat, CGPoint, CGSize, UIGestureRecognizer.State) -> Void = { _, _, _, _ in }

    func makeUIView(context: Context) -> TrackpadUIView {
        let view = TrackpadUIView()
        view.configure(
            onMove: onMove,
            onScroll: onScroll,
            onClick: onClick,
            onDragStart: onDragStart,
            onDragEnd: onDragEnd,
            onPinch: onPinch
        )
        return view
    }

    func updateUIView(_ uiView: TrackpadUIView, context: Context) {
        uiView.configure(
            onMove: onMove,
            onScroll: onScroll,
            onClick: onClick,
            onDragStart: onDragStart,
            onDragEnd: onDragEnd,
            onPinch: onPinch
        )
    }
}

final class TrackpadUIView: UIView, UIGestureRecognizerDelegate {
    private var onMove: ((CGSize, CGSize) -> Void)?
    private var onScroll: ((CGSize) -> Void)?
    private var onClick: ((UInt8) -> Void)?
    private var onDragStart: (() -> Void)?
    private var onDragEnd: (() -> Void)?
    private var onPinch: ((CGFloat, CGPoint, CGSize, UIGestureRecognizer.State) -> Void)?
    private var pinch: UIPinchGestureRecognizer?
    private var pinching = false
    private var dragging = false

    override init(frame: CGRect) {
        super.init(frame: frame)
        isMultipleTouchEnabled = true
        backgroundColor = .clear
        isAccessibilityElement = true
        accessibilityLabel = "Remote trackpad"
        accessibilityHint = "Drag to move the pointer, tap to click, two fingers to scroll."
        accessibilityTraits = .allowsDirectInteraction

        let pan = UIPanGestureRecognizer(target: self, action: #selector(handlePan(_:)))
        pan.minimumNumberOfTouches = 1
        pan.maximumNumberOfTouches = 1
        pan.delegate = self
        addGestureRecognizer(pan)

        let twoPan = UIPanGestureRecognizer(target: self, action: #selector(handleTwoPan(_:)))
        twoPan.minimumNumberOfTouches = 2
        twoPan.maximumNumberOfTouches = 2
        twoPan.delegate = self
        addGestureRecognizer(twoPan)

        let tap = UITapGestureRecognizer(target: self, action: #selector(handleTap(_:)))
        tap.numberOfTouchesRequired = 1
        tap.delegate = self
        addGestureRecognizer(tap)

        let twoTap = UITapGestureRecognizer(target: self, action: #selector(handleTwoTap(_:)))
        twoTap.numberOfTouchesRequired = 2
        twoTap.delegate = self
        addGestureRecognizer(twoTap)

        let long = UILongPressGestureRecognizer(target: self, action: #selector(handleLong(_:)))
        long.minimumPressDuration = 0.35
        long.numberOfTouchesRequired = 1
        long.delegate = self
        addGestureRecognizer(long)

        let pinch = UIPinchGestureRecognizer(target: self, action: #selector(handlePinch(_:)))
        pinch.delegate = self
        addGestureRecognizer(pinch)
        self.pinch = pinch
    }

    @available(*, unavailable)
    required init?(coder: NSCoder) {
        fatalError("init(coder:) has not been implemented")
    }

    func configure(
        onMove: @escaping (CGSize, CGSize) -> Void,
        onScroll: @escaping (CGSize) -> Void,
        onClick: @escaping (UInt8) -> Void,
        onDragStart: @escaping () -> Void,
        onDragEnd: @escaping () -> Void,
        onPinch: @escaping (CGFloat, CGPoint, CGSize, UIGestureRecognizer.State) -> Void = { _, _, _, _ in }
    ) {
        self.onMove = onMove
        self.onScroll = onScroll
        self.onClick = onClick
        self.onDragStart = onDragStart
        self.onDragEnd = onDragEnd
        self.onPinch = onPinch
    }

    @objc private func handlePan(_ gesture: UIPanGestureRecognizer) {
        let translation = gesture.translation(in: self)
        gesture.setTranslation(.zero, in: self)
        guard gesture.state == .changed else { return }
        onMove?(CGSize(width: translation.x, height: translation.y), bounds.size)
    }

    @objc private func handleTwoPan(_ gesture: UIPanGestureRecognizer) {
        let translation = gesture.translation(in: self)
        gesture.setTranslation(.zero, in: self)
        guard gesture.state == .changed, !pinching else { return }
        onScroll?(CGSize(width: translation.x, height: translation.y))
    }

    @objc private func handlePinch(_ gesture: UIPinchGestureRecognizer) {
        switch gesture.state {
        case .began, .changed:
            pinching = true
        case .ended, .cancelled, .failed:
            pinching = false
        default:
            break
        }
        onPinch?(gesture.scale, gesture.location(in: self), bounds.size, gesture.state)
        gesture.scale = 1
    }

    @objc private func handleTap(_ gesture: UITapGestureRecognizer) {
        onClick?(0)
    }

    @objc private func handleTwoTap(_ gesture: UITapGestureRecognizer) {
        onClick?(1)
    }

    @objc private func handleLong(_ gesture: UILongPressGestureRecognizer) {
        switch gesture.state {
        case .began:
            dragging = true
            onDragStart?()
        case .ended, .cancelled, .failed:
            if dragging {
                dragging = false
                onDragEnd?()
            }
        default:
            break
        }
    }

    func gestureRecognizer(
        _ gestureRecognizer: UIGestureRecognizer,
        shouldReceive touch: UITouch
    ) -> Bool {
        true
    }

    func gestureRecognizer(
        _ gestureRecognizer: UIGestureRecognizer,
        shouldRecognizeSimultaneouslyWith otherGestureRecognizer: UIGestureRecognizer
    ) -> Bool {
        let pair = [gestureRecognizer, otherGestureRecognizer]
        let hasPinch = pair.contains { $0 is UIPinchGestureRecognizer }
        let hasPan = pair.contains { $0 is UIPanGestureRecognizer }
        let hasLong = pair.contains { $0 is UILongPressGestureRecognizer }
        return hasPinch || (hasPan && hasLong)
    }
}
