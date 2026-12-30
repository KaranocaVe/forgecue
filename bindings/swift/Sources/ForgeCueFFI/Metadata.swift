import Foundation

/// Thin Swift-side namespace marker for ForgeCueFFI.
/// Actual UniFFI bindings are generated into `Generated/forgecue_ffi.swift`.
public enum ForgeCueFFIMetadata {
    public static var ffiContractVersion: String {
        ForgeCueFFI.ffiContractVersion()
    }
}
