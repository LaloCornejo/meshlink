import Foundation

/// Shortened Reed-Solomon code over GF(256) used by the pairing cloud.
///
/// A block is 13 data bytes plus 10 parity bytes (23 bytes, 184 bits) and
/// corrects up to five byte errors. The primitive polynomial is 0x11D and the
/// generator roots are α^0 through α^9.
enum ReedSolomon {
    static let dataCount = 13
    static let parityCount = 10
    static let totalCount = 23

    private static let expTable: [UInt8] = {
        var table = [UInt8](repeating: 0, count: 512)
        var value = 1
        for index in 0 ..< 255 {
            table[index] = UInt8(value)
            value <<= 1
            if value & 0x100 != 0 {
                value ^= 0x11D
            }
        }
        for index in 255 ..< 512 {
            table[index] = table[index - 255]
        }
        return table
    }()

    private static let logTable: [UInt8] = {
        var table = [UInt8](repeating: 0, count: 256)
        for index in 0 ..< 255 {
            table[Int(expTable[index])] = UInt8(index)
        }
        return table
    }()

    private static let generator: [UInt8] = {
        var coefficients: [UInt8] = [1]
        for index in 0 ..< parityCount {
            let root = expTable[index]
            var next = [UInt8](repeating: 0, count: coefficients.count + 1)
            for position in 0 ..< coefficients.count {
                next[position] ^= coefficients[position]
                next[position + 1] ^= multiply(coefficients[position], root)
            }
            coefficients = next
        }
        return coefficients
    }()

    static func multiply(_ left: UInt8, _ right: UInt8) -> UInt8 {
        guard left != 0, right != 0 else { return 0 }
        return expTable[Int(logTable[Int(left)]) + Int(logTable[Int(right)])]
    }

    static func divide(_ left: UInt8, _ right: UInt8) -> UInt8 {
        guard left != 0, right != 0 else { return 0 }
        let exponent = Int(logTable[Int(left)]) - Int(logTable[Int(right)]) + 255
        return expTable[exponent % 255]
    }

    /// Encode 13 data bytes into a 23-byte systematic block.
    static func encode(_ data: [UInt8]) -> [UInt8] {
        let message = Array(data.prefix(dataCount))
        precondition(message.count == dataCount, "Reed-Solomon needs 13 data bytes")
        var work = [UInt8](repeating: 0, count: totalCount)
        for index in 0 ..< dataCount {
            work[index] = message[index]
        }
        for index in 0 ..< dataCount {
            let coefficient = work[index]
            guard coefficient != 0 else { continue }
            for term in 0 ... parityCount {
                work[index + term] ^= multiply(generator[term], coefficient)
            }
        }
        var codeword = message
        codeword.append(contentsOf: work[dataCount ..< totalCount])
        return codeword
    }

    /// Correct up to five byte errors and return the 13 data bytes.
    static func decode(_ codeword: [UInt8]) -> [UInt8]? {
        guard codeword.count == totalCount else { return nil }
        var block = codeword
        let syndromes = computeSyndromes(block)
        if syndromes.allSatisfy({ $0 == 0 }) {
            return Array(block[0 ..< dataCount])
        }

        var locator: [UInt8] = [1]
        var previous: [UInt8] = [1]
        var length = 0
        var shift = 1
        var lastDiscrepancy: UInt8 = 1

        for step in 0 ..< parityCount {
            var discrepancy = syndromes[step]
            if length > 0 {
                for index in 1 ... length {
                    let coefficient = index < locator.count ? locator[index] : 0
                    discrepancy ^= multiply(coefficient, syndromes[step - index])
                }
            }
            if discrepancy == 0 {
                shift += 1
                continue
            }
            let saved = locator
            let scale = divide(discrepancy, lastDiscrepancy)
            let needed = previous.count + shift
            if locator.count < needed {
                locator.append(contentsOf: [UInt8](repeating: 0, count: needed - locator.count))
            }
            for index in 0 ..< previous.count {
                locator[index + shift] ^= multiply(scale, previous[index])
            }
            if 2 * length <= step {
                length = step + 1 - length
                previous = saved
                lastDiscrepancy = discrepancy
                shift = 1
            } else {
                shift += 1
            }
        }
        guard length > 0, length <= parityCount / 2, locator.count >= length + 1 else {
            return nil
        }
        locator = Array(locator.prefix(length + 1))

        var positions: [Int] = []
        for position in 0 ..< totalCount {
            let power = totalCount - 1 - position
            let inverseX = expTable[(255 - power % 255) % 255]
            var value = locator[length]
            for index in stride(from: length - 1, through: 0, by: -1) {
                value = multiply(value, inverseX) ^ locator[index]
            }
            if value == 0 {
                positions.append(position)
            }
        }
        guard positions.count == length else { return nil }

        // Error evaluator Ω(x) = S(x) Λ(x) mod x^8.
        var omega = [UInt8](repeating: 0, count: parityCount)
        for degree in 0 ..< parityCount {
            var sum: UInt8 = 0
            let upper = min(degree, length)
            for index in 0 ... upper {
                sum ^= multiply(locator[index], syndromes[degree - index])
            }
            omega[degree] = sum
        }

        for position in positions {
            let power = totalCount - 1 - position
            let inverseX = expTable[(255 - power % 255) % 255]
            var omegaValue: UInt8 = 0
            for index in stride(from: parityCount - 1, through: 0, by: -1) {
                omegaValue = multiply(omegaValue, inverseX) ^ omega[index]
            }
            // Formal derivative of Λ at inverseX: sum of odd terms.
            var derivative: UInt8 = 0
            var odd = length % 2 == 0 ? length - 1 : length
            while odd >= 1 {
                let term = multiply(locator[odd], expTable[(255 - ((odd - 1) * (power % 255)) % 255) % 255])
                derivative ^= term
                odd -= 2
            }
            guard derivative != 0 else { return nil }
            let x = expTable[power % 255]
            let magnitude = multiply(x, divide(omegaValue, derivative))
            block[position] ^= magnitude
        }

        guard computeSyndromes(block).allSatisfy({ $0 == 0 }) else { return nil }
        return Array(block[0 ..< dataCount])
    }

    private static func computeSyndromes(_ block: [UInt8]) -> [UInt8] {
        (0 ..< parityCount).map { index in
            let x = expTable[index]
            var value: UInt8 = 0
            for byte in block {
                value = multiply(value, x) ^ byte
            }
            return value
        }
    }
}
