using System.Buffers;
using System.Text.Json;

namespace NexBoxMonitor;

internal sealed class SensorJsonWriter : IDisposable
{
    private readonly ReusableBufferWriter _sensorBuffer = new(32 * 1024);
    private readonly ReusableBufferWriter _responseBuffer = new(32 * 1024);
    private readonly Utf8JsonWriter _sensorWriter;
    private readonly Utf8JsonWriter _responseWriter;

    public SensorJsonWriter()
    {
        JsonWriterOptions options = new()
        {
            Indented = false
        };
        _sensorWriter = new Utf8JsonWriter(_sensorBuffer, options);
        _responseWriter = new Utf8JsonWriter(_responseBuffer, options);
    }

    public void BeginSensors()
    {
        _sensorBuffer.Clear();
        _sensorWriter.Reset(_sensorBuffer);
        _sensorWriter.WriteStartArray();
    }

    public void WriteSensor(
        string hardware,
        string hardwareType,
        string? subHardware,
        string name,
        string sensorType,
        float value,
        string? unit)
    {
        _sensorWriter.WriteStartObject();
        _sensorWriter.WriteString("hardware", hardware);
        _sensorWriter.WriteString("hardwareType", hardwareType);
        _sensorWriter.WriteString("subHardware", subHardware);
        _sensorWriter.WriteString("name", name);
        _sensorWriter.WriteString("sensorType", sensorType);
        _sensorWriter.WriteNumber("value", value);
        _sensorWriter.WriteString("unit", unit);
        _sensorWriter.WriteEndObject();
    }

    public void WriteSensor(SensorReading reading)
    {
        WriteSensor(
            reading.Hardware,
            reading.HardwareType,
            reading.SubHardware,
            reading.Name,
            reading.SensorType,
            reading.Value,
            reading.Unit);
    }

    public void EndSensors()
    {
        _sensorWriter.WriteEndArray();
        _sensorWriter.Flush();
    }

    public void BuildResponse(DateTime updatedAt)
    {
        _responseBuffer.Clear();
        _responseWriter.Reset(_responseBuffer);
        _responseWriter.WriteStartObject();
        _responseWriter.WriteString("updatedAt", updatedAt.ToString("o"));
        _responseWriter.WritePropertyName("sensors");
        _responseWriter.WriteRawValue(
            new ReadOnlySpan<byte>(_sensorBuffer.Buffer, 0, _sensorBuffer.Count),
            skipInputValidation: true);
        _responseWriter.WriteEndObject();
        _responseWriter.Flush();
    }

    public void WriteLine(Stream output)
    {
        output.Write(_responseBuffer.Buffer, 0, _responseBuffer.Count);
        output.WriteByte(13);
        output.WriteByte(10);
        output.Flush();
    }

    public void Dispose()
    {
        _sensorWriter.Dispose();
        _responseWriter.Dispose();
    }
}

internal sealed class ReusableBufferWriter : IBufferWriter<byte>
{
    private byte[] _buffer;
    private int _written;

    public ReusableBufferWriter(int initialCapacity)
    {
        _buffer = new byte[Math.Max(initialCapacity, 256)];
    }

    public byte[] Buffer => _buffer;
    public int Count => _written;

    public void Clear()
    {
        _written = 0;
    }

    public void Advance(int count)
    {
        if (count < 0 || _written > _buffer.Length - count)
            throw new ArgumentOutOfRangeException(nameof(count));
        _written += count;
    }

    public Memory<byte> GetMemory(int sizeHint = 0)
    {
        EnsureCapacity(sizeHint);
        return new Memory<byte>(_buffer, _written, _buffer.Length - _written);
    }

    public Span<byte> GetSpan(int sizeHint = 0)
    {
        EnsureCapacity(sizeHint);
        return new Span<byte>(_buffer, _written, _buffer.Length - _written);
    }

    private void EnsureCapacity(int sizeHint)
    {
        if (sizeHint < 1)
            sizeHint = 256;

        int remaining = _buffer.Length - _written;
        if (remaining >= sizeHint)
            return;

        int required = _written + sizeHint;
        int doubled = _buffer.Length > int.MaxValue / 2
            ? int.MaxValue
            : _buffer.Length * 2;
        int newCapacity = Math.Max(required, doubled);
        Array.Resize(ref _buffer, newCapacity);
    }
}
