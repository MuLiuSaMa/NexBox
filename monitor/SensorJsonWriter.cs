using System.Globalization;
using System.Text;

namespace NexBoxMonitor;

/// <summary>
/// 手写 JSON 输出（替代 System.Text.Json 的 Utf8JsonWriter/反射序列化）：
/// 省掉 System.Text.Json / Encodings.Web 程序集与 JsonSerializer 类型元数据缓存，
/// 只用两个可复用 byte[] 缓冲，稳态零额外托管分配。
/// </summary>
internal sealed class SensorJsonWriter : IDisposable
{
    private const string HexDigits = "0123456789abcdef";

    private byte[] _sensorBuf = new byte[16 * 1024];
    private int _sensorLen;
    private byte[] _responseBuf = new byte[16 * 1024];
    private int _responseLen;
    private byte[] _textScratch = new byte[1024];

    public void BeginSensors()
    {
        _sensorLen = 0;
        AppendByte(ref _sensorBuf, ref _sensorLen, (byte)'[');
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
        if (_sensorLen > 1)
            AppendByte(ref _sensorBuf, ref _sensorLen, (byte)',');

        AppendAscii(ref _sensorBuf, ref _sensorLen, "{\"hardware\":");
        AppendString(ref _sensorBuf, ref _sensorLen, hardware);
        AppendAscii(ref _sensorBuf, ref _sensorLen, ",\"hardwareType\":");
        AppendString(ref _sensorBuf, ref _sensorLen, hardwareType);
        AppendAscii(ref _sensorBuf, ref _sensorLen, ",\"subHardware\":");
        if (subHardware is null)
            AppendAscii(ref _sensorBuf, ref _sensorLen, "null");
        else
            AppendString(ref _sensorBuf, ref _sensorLen, subHardware);
        AppendAscii(ref _sensorBuf, ref _sensorLen, ",\"name\":");
        AppendString(ref _sensorBuf, ref _sensorLen, name);
        AppendAscii(ref _sensorBuf, ref _sensorLen, ",\"sensorType\":");
        AppendString(ref _sensorBuf, ref _sensorLen, sensorType);
        AppendAscii(ref _sensorBuf, ref _sensorLen, ",\"value\":");
        AppendFloat(ref _sensorBuf, ref _sensorLen, value);
        AppendAscii(ref _sensorBuf, ref _sensorLen, ",\"unit\":");
        if (unit is null)
            AppendAscii(ref _sensorBuf, ref _sensorLen, "null");
        else
            AppendString(ref _sensorBuf, ref _sensorLen, unit);
        AppendByte(ref _sensorBuf, ref _sensorLen, (byte)'}');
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
        AppendByte(ref _sensorBuf, ref _sensorLen, (byte)']');
    }

    public void BuildResponse(DateTime updatedAt)
    {
        _responseLen = 0;
        AppendAscii(ref _responseBuf, ref _responseLen, "{\"updatedAt\":");
        AppendString(ref _responseBuf, ref _responseLen, updatedAt.ToString("o", CultureInfo.InvariantCulture));
        AppendAscii(ref _responseBuf, ref _responseLen, ",\"sensors\":");
        AppendBytes(ref _responseBuf, ref _responseLen, _sensorBuf, _sensorLen);
        AppendByte(ref _responseBuf, ref _responseLen, (byte)'}');
    }

    public void WriteLine(Stream output)
    {
        output.Write(_responseBuf, 0, _responseLen);
        output.WriteByte(13);
        output.WriteByte(10);
        output.Flush();
    }

    public void Dispose()
    {
    }

    private void AppendString(ref byte[] buf, ref int len, string value)
    {
        AppendByte(ref buf, ref len, (byte)'"');
        int max = Encoding.UTF8.GetMaxByteCount(value.Length);
        if (_textScratch.Length < max)
            _textScratch = new byte[max];
        int n = Encoding.UTF8.GetBytes(value, 0, value.Length, _textScratch, 0);
        for (int i = 0; i < n; i++)
        {
            byte b = _textScratch[i];
            switch (b)
            {
                case (byte)'"':
                    AppendAscii(ref buf, ref len, "\\\"");
                    break;
                case (byte)'\\':
                    AppendAscii(ref buf, ref len, "\\\\");
                    break;
                case (byte)'\n':
                    AppendAscii(ref buf, ref len, "\\n");
                    break;
                case (byte)'\r':
                    AppendAscii(ref buf, ref len, "\\r");
                    break;
                case (byte)'\t':
                    AppendAscii(ref buf, ref len, "\\t");
                    break;
                case 8:
                    AppendAscii(ref buf, ref len, "\\b");
                    break;
                case 12:
                    AppendAscii(ref buf, ref len, "\\f");
                    break;
                default:
                    if (b < 0x20)
                    {
                        EnsureCapacity(ref buf, len, 6);
                        buf[len++] = (byte)'\\';
                        buf[len++] = (byte)'u';
                        buf[len++] = (byte)'0';
                        buf[len++] = (byte)'0';
                        buf[len++] = (byte)HexDigits[b >> 4];
                        buf[len++] = (byte)HexDigits[b & 0xF];
                    }
                    else
                    {
                        EnsureCapacity(ref buf, len, 1);
                        buf[len++] = b;
                    }
                    break;
            }
        }
        AppendByte(ref buf, ref len, (byte)'"');
    }

    private static void AppendFloat(ref byte[] buf, ref int len, float value)
    {
        string s = value.ToString("R", CultureInfo.InvariantCulture);
        EnsureCapacity(ref buf, len, s.Length);
        for (int i = 0; i < s.Length; i++)
            buf[len++] = (byte)s[i];
    }

    private static void AppendAscii(ref byte[] buf, ref int len, string ascii)
    {
        EnsureCapacity(ref buf, len, ascii.Length);
        for (int i = 0; i < ascii.Length; i++)
            buf[len++] = (byte)ascii[i];
    }

    private static void AppendByte(ref byte[] buf, ref int len, byte b)
    {
        EnsureCapacity(ref buf, len, 1);
        buf[len++] = b;
    }

    private static void AppendBytes(ref byte[] buf, ref int len, byte[] src, int srcLen)
    {
        if (srcLen <= 0)
            return;
        EnsureCapacity(ref buf, len, srcLen);
        Array.Copy(src, 0, buf, len, srcLen);
        len += srcLen;
    }

    private static void EnsureCapacity(ref byte[] buf, int len, int extra)
    {
        int required = len + extra;
        if (required <= buf.Length)
            return;
        int newSize = buf.Length;
        while (newSize < required)
            newSize = newSize > int.MaxValue / 2 ? int.MaxValue : newSize * 2;
        Array.Resize(ref buf, newSize);
    }
}
