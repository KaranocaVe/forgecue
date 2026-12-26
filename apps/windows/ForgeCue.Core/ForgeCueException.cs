using System.Text.Json;

namespace ForgeCue.Core;

/// <summary>
/// Typed exception surfaced when <c>forgecue_cabi</c> returns a structured <see cref="CabiError"/>.
/// </summary>
public sealed class ForgeCueException : Exception
{
    public string Code { get; }
    public string Kind { get; }
    public ushort? HttpStatus { get; }
    public ulong? RetryAfterSecs { get; }
    public bool SsoRequired { get; }

    public ForgeCueException(
        string code,
        string kind,
        string message,
        ushort? httpStatus = null,
        ulong? retryAfterSecs = null,
        bool ssoRequired = false)
        : base(string.IsNullOrWhiteSpace(message) ? $"{code} ({kind})" : message)
    {
        Code = code;
        Kind = kind;
        HttpStatus = httpStatus;
        RetryAfterSecs = retryAfterSecs;
        SsoRequired = ssoRequired;
    }

    public static ForgeCueException FromErrorJson(string? errorJson)
    {
        if (string.IsNullOrWhiteSpace(errorJson))
        {
            return new ForgeCueException("unknown", "unknown", "Unknown ForgeCue core error");
        }

        try
        {
            CabiError? parsed = JsonSerializer.Deserialize<CabiError>(errorJson, ForgeCueJson.ReadOptions);
            if (parsed is not null)
            {
                return new ForgeCueException(
                    parsed.Code,
                    parsed.Kind,
                    parsed.Message,
                    parsed.HttpStatus,
                    parsed.RetryAfterSecs,
                    parsed.SsoRequired);
            }
        }
        catch (JsonException)
        {
            // Fall through with raw error text.
        }

        return new ForgeCueException("core", "unknown", errorJson);
    }
}
