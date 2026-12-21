using System.Net;

namespace Geors.Client;

/// <summary>
/// An error response from either API. Both services report errors as a JSON body: the raw geors API as
/// <c>{"error":"message"}</c> (400 bad input, 500 internal), the composed sidecar as
/// <c>{"error":{"code":"...","message":"..."}}</c> (400, 404, 502, 503).
/// </summary>
public sealed class GeorsApiException : Exception
{
    /// <summary>Creates the exception for a non-success response.</summary>
    /// <param name="message">The message from the response body, or the HTTP reason phrase.</param>
    /// <param name="statusCode">The HTTP status code.</param>
    /// <param name="errorCode">The composed API's error code, when the body carried one.</param>
    /// <param name="requestUri">The absolute URI that was requested.</param>
    /// <param name="responseBody">The raw response body, unparsed.</param>
    /// <param name="innerException">The underlying failure, when any.</param>
    public GeorsApiException(
        string message,
        HttpStatusCode statusCode,
        string? errorCode = null,
        Uri? requestUri = null,
        string? responseBody = null,
        Exception? innerException = null)
        : base(message, innerException)
    {
        StatusCode = statusCode;
        ErrorCode = errorCode;
        RequestUri = requestUri;
        ResponseBody = responseBody;
    }

    /// <summary>The HTTP status code of the failed response.</summary>
    public HttpStatusCode StatusCode { get; }

    /// <summary>
    /// The composed API's machine-readable code: <c>bad_request</c>, <c>not_found</c>,
    /// <c>upstream_error</c> or <c>busy</c>. Null for the raw API, which has no code field.
    /// </summary>
    public string? ErrorCode { get; }

    /// <summary>The absolute URI that was requested, when known.</summary>
    public Uri? RequestUri { get; }

    /// <summary>The response body exactly as received, when one was readable.</summary>
    public string? ResponseBody { get; }

    /// <summary>True for a 4xx status: the request was wrong, retrying it unchanged will fail the same way.</summary>
    public bool IsRequestError => (int)StatusCode is >= 400 and < 500;

    /// <summary>True for a 5xx status: the loaded data could not answer; retry once, then report it.</summary>
    public bool IsServerError => (int)StatusCode >= 500;

    /// <summary>True for the composed API's <c>503 busy</c>, which is worth retrying.</summary>
    public bool IsBusy => (int)StatusCode == 503
        || string.Equals(ErrorCode, "busy", StringComparison.OrdinalIgnoreCase);
}

/// <summary>
/// A response arrived with a success status but its body was empty or could not be read as the type the
/// contract describes.
/// </summary>
public sealed class GeorsProtocolException : Exception
{
    /// <summary>Creates the exception.</summary>
    /// <param name="message">What could not be parsed.</param>
    /// <param name="requestUri">The absolute URI that was requested.</param>
    /// <param name="responseBody">The response body exactly as received, when one was readable.</param>
    /// <param name="innerException">The underlying parse failure, when any.</param>
    public GeorsProtocolException(
        string message,
        Uri? requestUri = null,
        string? responseBody = null,
        Exception? innerException = null)
        : base(message, innerException)
    {
        RequestUri = requestUri;
        ResponseBody = responseBody;
    }

    /// <summary>The absolute URI that was requested, when known.</summary>
    public Uri? RequestUri { get; }

    /// <summary>The response body exactly as received, when one was readable.</summary>
    public string? ResponseBody { get; }
}
