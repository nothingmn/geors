using System.Text.Json;
using System.Text.Json.Serialization;

namespace Geors.Client;

/// <summary>
/// Reads a JSON array into a <see cref="List{T}"/> that is never null and never holds a null element.
/// </summary>
/// <remarks>
/// The contract says these members are arrays and never null, so they are modelled as non-nullable
/// lists. Without this converter that promise was only true when the source happened to spell the
/// member the way we expected: an explicit <c>null</c> for the whole array, or a <c>null</c> where an
/// element belongs, left a null in a member whose type says it cannot be one, and the caller's
/// <c>foreach</c> or <c>.Count</c> failed with a <see cref="NullReferenceException"/> from a promise the
/// model made. Members where null carries meaning (for example <c>/status</c>'s <c>sources</c>, absent
/// when there is no registry) deliberately do not use it.
/// </remarks>
/// <typeparam name="T">The element type.</typeparam>
public sealed class GeorsListConverter<T> : JsonConverter<List<T>>
{
    /// <summary>
    /// A JSON <c>null</c> reaches <see cref="Read"/> rather than being assigned to the member, which is
    /// the whole point: null is read as an empty list.
    /// </summary>
    public override bool HandleNull => true;

    /// <summary>Reads an array, tolerating a null array or a null element.</summary>
    /// <param name="reader">The reader.</param>
    /// <param name="typeToConvert">The declared type, <c>List&lt;T&gt;</c>.</param>
    /// <param name="options">The serializer options in force.</param>
    /// <returns>A list, possibly empty, never null.</returns>
    /// <exception cref="JsonException">The member is neither null nor an array.</exception>
    public override List<T> Read(ref Utf8JsonReader reader, Type typeToConvert, JsonSerializerOptions options)
    {
        if (reader.TokenType == JsonTokenType.Null)
        {
            return new List<T>();
        }

        if (reader.TokenType != JsonTokenType.StartArray)
        {
            throw new JsonException(
                $"Expected an array of {typeof(T).Name} or null, found {reader.TokenType}.");
        }

        var items = new List<T>();
        while (reader.Read())
        {
            if (reader.TokenType == JsonTokenType.EndArray)
            {
                return items;
            }

            if (reader.TokenType == JsonTokenType.Null)
            {
                continue;
            }

            var item = JsonSerializer.Deserialize<T>(ref reader, options);
            if (item is not null)
            {
                items.Add(item);
            }
        }

        throw new JsonException($"The array of {typeof(T).Name} ended without a closing bracket.");
    }

    /// <summary>Writes the list as an array, skipping any null element.</summary>
    /// <param name="writer">The writer.</param>
    /// <param name="value">The list.</param>
    /// <param name="options">The serializer options in force.</param>
    public override void Write(Utf8JsonWriter writer, List<T> value, JsonSerializerOptions options)
    {
        writer.WriteStartArray();
        foreach (var item in value)
        {
            if (item is null)
            {
                continue;
            }

            JsonSerializer.Serialize(writer, item, options);
        }

        writer.WriteEndArray();
    }
}
